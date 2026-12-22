// The belly setup of the character creator (code/content/client/preferences/belly_setup.dm): the slot's bellies on an offstage setup body,
// edited through the Vore Panel in setup mode from the creator's Bellies tab, saved with the same serializer a live body uses.

/// The vore save a test's preferences edit (a test stub has no client to hold one): belly_setup_store() of a real creator reads client.prefs_vr.
/datum/preferences/test_stub/var/datum/vore_preferences/test_vore_store

/datum/preferences/test_stub/belly_setup_store()
	return test_vore_store || ..()

/// A vore save with a scratch file, seeded with the bellies of a body that has the default Stomach and a "Gut".
/proc/belly_setup_test_store(datum/unit_test/test) as /datum/vore_preferences
	var/datum/vore_preferences/store = test.allocate(/datum/vore_preferences)
	store.path = "data/belly_setup_tests/[world.realtime]_[rand(1, 99999)]/vore.json"
	var/mob/living/carbon/human/seed = test.allocate(/mob/living/carbon/human, test.run_loc_floor_bottom_left)
	seed.fully_replace_character_name(null, "Belly Setup Seed") // the default Stomach's description names its body: every seed is named alike
	store.load_bellies_onto(seed)
	var/obj/belly/gut = new /obj/belly(seed)
	gut.name = "Gut"
	store.store_bellies_of(seed)
	return store

/// The names of a body's bellies, in order.
/proc/belly_setup_test_names(mob/M) as /list
	var/list/names = list()
	for(var/obj/belly/B as anything in M.vore_organs)
		names += B.name
	return names

/// The names of the bellies a vore save holds, in order (each blob loaded on a scratch body).
/proc/belly_setup_test_saved_names(datum/unit_test/test, datum/vore_preferences/store) as /list
	var/mob/living/carbon/human/probe = test.allocate(/mob/living/carbon/human, test.run_loc_floor_bottom_left)
	store.load_bellies_onto(probe)
	return belly_setup_test_names(probe)

/// The same edits on the setup body (through the setup-mode panel, by a lobby mob) and on a live body (through its own panel) save the same
/// bellies; a fresh body loaded from the slot has them; the lobby mob and the live body that were not edited keep theirs.
/datum/unit_test/belly_setup_round_trip

/datum/unit_test/belly_setup_round_trip/Run()
	var/datum/vore_preferences/store = belly_setup_test_store(src)
	var/datum/vore_preferences/live_store = belly_setup_test_store(src)
	var/datum/preferences/test_stub/prefs = palette_test_prefs()
	var/mob/new_player/lobby = allocate(/mob/new_player)

	// The Preferences tab opens on the lobby mob before the Bellies tab gets a setup body.
	var/datum/vore_preferences/empty_slot = allocate(/datum/vore_preferences)
	empty_slot.load_bellies_onto(lobby)
	TEST_ASSERT_EQUAL(LAZYLEN(lobby.vore_organs), 0, "an empty slot never creates a default belly on a lobby")
	TEST_ASSERT_NULL(lobby.soulgem, "an empty slot never creates a soulcatcher on a lobby")
	var/saved_organs = json_encode(store.belly_prefs)
	var/saved_gem = json_encode(store.soulcatcher_prefs)
	store.load_bellies_onto(lobby)
	TEST_ASSERT_EQUAL(LAZYLEN(lobby.vore_organs), 0, "saved bellies are not materialized on the lobby")
	TEST_ASSERT_NULL(lobby.soulgem, "a saved soulcatcher is not materialized on the lobby")
	store.store_bellies_of(lobby)
	TEST_ASSERT_EQUAL(json_encode(store.belly_prefs), saved_organs, "saving lobby settings keeps the slot's bellies")
	TEST_ASSERT_EQUAL(json_encode(store.soulcatcher_prefs), saved_gem, "saving lobby settings keeps the slot's soulcatcher")

	var/mob/living/carbon/human/dummy/body = prefs.belly_setup_ensure(store)
	TEST_ASSERT_NOTNULL(body, "the setup body is made")
	TEST_ASSERT_EQUAL(prefs.belly_setup_ensure(store), body, "and made once")
	TEST_ASSERT_NULL(body.loc, "it is in no turf")
	for(var/registry_id in list(REGISTRY_MOBS, REGISTRY_LIVING_MOBS, REGISTRY_HUMANS))
		TEST_ASSERT(!(body in REGISTRY_MEMBERS(registry_id)), "it is in no mob registry a round reads ([registry_id])")
	TEST_ASSERT_EQUAL(json_encode(belly_setup_test_names(body)), json_encode(list("Stomach", "Gut")), "it holds the slot's bellies")
	var/datum/vore_look/panel = prefs.belly_setup_panel()
	TEST_ASSERT(panel?.is_setup(), "its panel is in setup mode")
	TEST_ASSERT_EQUAL(panel.host(), body, "and edits the setup body")

	// The same edits on a live body, through its own panel.
	var/mob/living/carbon/human/live = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	live_store.load_bellies_onto(live)
	var/datum/vore_look/live_panel = new /datum/vore_look(live)
	for(var/list/edit_pair in list(list(lobby, panel), list(live, live_panel)))
		var/mob/actor = edit_pair[1]
		var/datum/vore_look/edited = edit_pair[2]
		var/datum/op_result/result = op_ui_act(actor, edited, "set_attribute", list("attribute" = "b_feedable", "val" = 1))
		TEST_ASSERT(result && (result.outcome & ACT_COMMITTED), "a belly setting is accepted ([edited.is_setup() ? "setup" : "live"])")
		result = op_ui_act(actor, edited, "newbelly", list("val" = "Crop"))
		TEST_ASSERT(result && (result.outcome & ACT_COMMITTED), "a new belly is accepted ([edited.is_setup() ? "setup" : "live"])")
		var/obj/belly/gut
		for(var/obj/belly/B as anything in edited.host().vore_organs)
			if(B.name == "Gut")
				gut = B
		set_vore_selected(edited.host(), gut)
		edited.vore_delete_belly_apply()
	TEST_ASSERT(panel.unsaved_changes, "the setup panel marks the edits not written yet")
	TEST_ASSERT_EQUAL(json_encode(belly_setup_test_names(body)), json_encode(list("Stomach", "Crop")), "the setup body has the edits")
	TEST_ASSERT_EQUAL(LAZYLEN(lobby.vore_organs), 0, "the lobby mob that pressed the buttons got no bellies of its own")

	TEST_ASSERT(prefs.belly_setup_save(store), "the setup body saves to the slot")
	TEST_ASSERT(!panel.unsaved_changes, "and is no longer marked as holding an edit")
	TEST_ASSERT(fexists(store.path), "the vore save's file is written")
	live_store.store_bellies_of(live)
	TEST_ASSERT_EQUAL(json_encode(store.belly_prefs), json_encode(live_store.belly_prefs), "the slot holds what the live path saves for the same edits")
	TEST_ASSERT_EQUAL(json_encode(belly_setup_test_saved_names(src, store)), json_encode(list("Stomach", "Crop")), "a fresh body from the slot has the edited bellies")
	var/mob/living/carbon/human/spawned = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	store.load_bellies_onto(spawned)
	var/obj/belly/first = spawned.vore_organs[1]
	var/obj/belly/live_first = live.vore_organs[1]
	TEST_ASSERT_EQUAL(first.is_feedable, live_first.is_feedable, "and the edited setting")
	qdel(live_panel)
	prefs.belly_setup_end("test over", store)
	fdel(prefs.path)
	qdel(prefs, TRUE) // preferences refuse an unforced delete: this test owns its fixture
	fdel(store.path)

/// In setup mode, what needs a body in the round or is a character setting is refused by the op itself, not only hidden.
/datum/unit_test/belly_setup_refuses_world_ops

/datum/unit_test/belly_setup_refuses_world_ops/Run()
	var/datum/vore_preferences/store = belly_setup_test_store(src)
	var/datum/preferences/test_stub/prefs = palette_test_prefs()
	var/mob/new_player/lobby = allocate(/mob/new_player)
	prefs.belly_setup_ensure(store)
	var/datum/vore_look/panel = prefs.belly_setup_panel()
	var/list/refused = list(
		"check_belly_liquid" = list(),
		"fix_vore_effects" = list(),
		"soulcatcher_release_all" = list(),
		"adjust_own_size" = list("new_mob_size" = 1),
		"toggle_digest" = list(),
		"change_tab" = list("tab" = 1),
		"change_vore_tab" = list("tab" = 6),
		"set_attribute" = list("attribute" = "b_preview_belly", "val" = 1),
		"saveprefs" = list(),
		"reloadprefs" = list(),
	)
	for(var/action in refused)
		var/datum/op_result/result = op_ui_act(lobby, panel, action, refused[action])
		TEST_ASSERT(result && result.outcome == ACT_REFUSED, "[action] [json_encode(refused[action])] is refused in setup mode (outcome [result?.outcome])")
	var/datum/op_result/allowed = op_ui_act(lobby, panel, "change_tab", list("tab" = 2))
	TEST_ASSERT(allowed && (allowed.outcome & ACT_COMMITTED), "the Soulcatcher tab is allowed")
	allowed = op_ui_act(lobby, panel, "toggle_self_catching", list())
	TEST_ASSERT(allowed && (allowed.outcome & ACT_COMMITTED), "a soulcatcher setting is allowed")

	// The same ops on a live body's own panel are not refused by setup mode.
	var/mob/living/carbon/human/live = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/datum/vore_look/live_panel = new /datum/vore_look(live)
	var/datum/op_result/live_result = op_ui_act(live, live_panel, "toggle_digest", list())
	TEST_ASSERT(live_result && (live_result.outcome & ACT_COMMITTED), "a live panel still toggles a setting")
	qdel(live_panel)
	prefs.belly_setup_end("test over", store)
	fdel(prefs.path)
	qdel(prefs, TRUE) // preferences refuse an unforced delete: this test owns its fixture
	fdel(store.path)

/// A slot switch rebuilds the setup body from the slot; the creator closing saves unsaved edits and deletes the body.
/datum/unit_test/belly_setup_rebuild_and_close

/datum/unit_test/belly_setup_rebuild_and_close/Run()
	var/datum/vore_preferences/store = belly_setup_test_store(src)
	var/datum/preferences/test_stub/prefs = palette_test_prefs()
	var/mob/new_player/lobby = allocate(/mob/new_player)
	var/datum/preference_editor/vore_bellies/editor = GLOB.preference_editors_by_key["vore_bellies"]
	TEST_ASSERT_NOTNULL(editor, "the Bellies tab's editor is registered")
	TEST_ASSERT_EQUAL(editor.category, "bellies", "on its own tab")
	TEST_ASSERT("bellies" in character_category_index("human"), "which a human character has")
	TEST_ASSERT(!("bellies" in character_category_index("pai")), "and a pAI does not")
	TEST_ASSERT_EQUAL(editor.handle_action(prefs, "newbelly", list("val" = "Crop"), lobby), PREF_UPDATE_REJECTED, "a mob that is not the creator's player cannot edit its bellies")

	var/mob/living/carbon/human/dummy/body = prefs.belly_setup_ensure(store)
	var/datum/vore_look/panel = prefs.belly_setup_panel()
	TEST_ASSERT_EQUAL(json_encode(belly_setup_test_names(body)), json_encode(list("Stomach", "Gut")), "the setup body has the slot's bellies")

	// Another slot is loaded: the vore save now holds other bellies, and the body follows it.
	var/mob/living/carbon/human/other = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/datum/vore_preferences/other_store = allocate(/datum/vore_preferences)
	other_store.load_bellies_onto(other)
	var/obj/belly/maw = new /obj/belly(other)
	maw.name = "Maw"
	other_store.store_bellies_of(other)
	store.belly_prefs = other_store.belly_prefs
	store.soulcatcher_prefs = other_store.soulcatcher_prefs
	op_ui_act(lobby, panel, "newbelly", list("val" = "Crop"))
	TEST_ASSERT(prefs.belly_setup_rebuild(null, "test slot switch", store), "the setup body is rebuilt")
	TEST_ASSERT_EQUAL(json_encode(belly_setup_test_names(body)), json_encode(list("Stomach", "Maw")), "from the new slot's bellies")
	TEST_ASSERT(!panel.unsaved_changes, "with nothing unsaved")

	// An edit left unsaved is written when the creator closes.
	op_ui_act(lobby, panel, "newbelly", list("val" = "Crop"))
	TEST_ASSERT(prefs.belly_setup_end("test close", store), "the setup ends")
	TEST_ASSERT(QDELETED(body), "the setup body is deleted")
	TEST_ASSERT_NULL(prefs.belly_setup_body, "and the creator holds none")
	TEST_ASSERT(QDELETED(panel), "its panel goes with it")
	for(var/registry_id in list(REGISTRY_MOBS, REGISTRY_LIVING_MOBS, REGISTRY_HUMANS))
		TEST_ASSERT(!(body in REGISTRY_MEMBERS(registry_id)), "no mob registry holds it ([registry_id])")
	TEST_ASSERT_EQUAL(json_encode(belly_setup_test_saved_names(src, store)), json_encode(list("Stomach", "Maw", "Crop")), "the unsaved edit reached the slot")
	fdel(prefs.path)
	qdel(prefs, TRUE) // preferences refuse an unforced delete: this test owns its fixture
	fdel(store.path)

/// The names of the bellies in the Bellies tab's panel data, in order.
/proc/belly_setup_test_tab_names(list/tab) as /list
	var/list/names = list()
	for(var/list/row in tab?["panel"]?["our_bellies"])
		names += row["name"]
	return names

/// The Bellies tab carries the setup-mode panel's own window data, without any window of the panel open: asking for it makes the setup body.
/datum/unit_test/belly_setup_tab_data

/datum/unit_test/belly_setup_tab_data/Run()
	var/datum/preferences/test_stub/prefs = palette_test_prefs()
	prefs.test_vore_store = belly_setup_test_store(src)
	var/datum/preference_editor/vore_bellies/editor = GLOB.preference_editors_by_key["vore_bellies"]
	TEST_ASSERT_NULL(prefs.belly_setup_body, "no setup body before the tab's data is asked for")
	var/list/tab = editor.build_ui_data(prefs)
	TEST_ASSERT_NOTNULL(prefs.belly_setup_body, "asking for the tab's data makes the setup body")
	var/datum/vore_look/panel = prefs.belly_setup_panel()
	TEST_ASSERT_EQUAL(LAZYLEN(panel.open_tguis), 0, "and opens no Vore Panel window")
	TEST_ASSERT(tab["panel"]?["setup"], "the tab's panel data is the setup-mode panel's")
	TEST_ASSERT_EQUAL(json_encode(belly_setup_test_tab_names(tab)), json_encode(list("Stomach", "Gut")), "it lists the slot's bellies")
	TEST_ASSERT_EQUAL(tab["panel"]?["selected"]?["belly_name"], "Stomach", "and carries the selected belly's editor data")
	TEST_ASSERT_EQUAL(tab["slot"], prefs.default_slot, "for the open slot")
	var/list/static_data = editor.build_ui_static_data(prefs)
	TEST_ASSERT_EQUAL(static_data["max_belly_name"], BELLIES_NAME_MAX, "the panel's static data comes with the tab's catalog")
	prefs.belly_setup_end("test over")
	fdel(prefs.path)
	qdel(prefs, TRUE) // preferences refuse an unforced delete: this test owns its fixture

/// Through the Bellies tab, each action setup mode refuses is still refused by the panel's op (nothing changes); allowed ones run.
/datum/unit_test/belly_setup_tab_refusals

/datum/unit_test/belly_setup_tab_refusals/Run()
	var/datum/preferences/test_stub/prefs = palette_test_prefs()
	prefs.test_vore_store = belly_setup_test_store(src)
	var/mob/new_player/lobby = allocate(/mob/new_player)
	var/datum/preference_editor/vore_bellies/editor = GLOB.preference_editors_by_key["vore_bellies"]
	editor.build_ui_data(prefs)
	var/mob/living/carbon/human/dummy/body = prefs.belly_setup_body
	var/datum/vore_look/panel = prefs.belly_setup_panel()
	var/obj/belly/first = body.vore_organs[1]
	var/feedable_before = first.is_feedable
	var/list/refused = list(
		"check_belly_liquid" = list(),
		"transfer_liquid" = list(),
		"fix_vore_effects" = list(),
		"print_belly_settings" = list(),
		"soulcatcher_release_all" = list(),
		"soulcatcher_erase_all" = list(),
		"adjust_own_size" = list("new_mob_size" = 1),
		"toggle_digest" = list(),
		"set_spont_belly" = list("attribute" = "spont_belly_rear", "val" = "Stomach"),
		"change_tab" = list("tab" = 1),
		"change_vore_tab" = list("tab" = 6),
		"set_attribute" = list("attribute" = "b_preview_belly", "val" = 1),
		"saveprefs" = list(),
		"reloadprefs" = list(),
		"loadprefsfromslot" = list(),
	)
	for(var/action in refused)
		TEST_ASSERT_EQUAL(editor.pass_to_panel(prefs, action, refused[action], lobby, null), PREF_UPDATE_REJECTED, "[action] [json_encode(refused[action])] is refused through the Bellies tab")
	TEST_ASSERT_EQUAL(panel.active_tab, 0, "a refused tab change changed nothing")
	TEST_ASSERT_EQUAL(editor.pass_to_panel(prefs, "no_such_action", list(), lobby, null), PREF_UPDATE_REJECTED, "an action the panel has no op for is refused")
	TEST_ASSERT_EQUAL(editor.pass_to_panel(prefs, "set_attribute", list("attribute" = "b_feedable", "val" = 1), lobby, null), PREF_UPDATE_ACCEPTED, "a belly setting is accepted")
	TEST_ASSERT_EQUAL(first.is_feedable, !feedable_before, "and applied to the setup body's belly")
	TEST_ASSERT_EQUAL(editor.pass_to_panel(prefs, "change_tab", list("tab" = 2), lobby, null), PREF_UPDATE_ACCEPTED, "the Soulcatcher tab is allowed")
	TEST_ASSERT_EQUAL(LAZYLEN(lobby.vore_organs), 0, "the lobby mob that sent them got no bellies of its own")
	prefs.belly_setup_end("test over")
	fdel(prefs.path)
	qdel(prefs, TRUE) // preferences refuse an unforced delete: this test owns its fixture

/// A confirmation of the panel (delete a belly) sent from the creator's window is asked for that window, and answering it deletes the belly.
/datum/unit_test/belly_setup_tab_question

/datum/unit_test/belly_setup_tab_question/Run()
	var/datum/preferences/test_stub/prefs = palette_test_prefs()
	prefs.test_vore_store = belly_setup_test_store(src)
	var/mob/new_player/lobby = allocate(/mob/new_player)
	var/datum/preference_editor/vore_bellies/editor = GLOB.preference_editors_by_key["vore_bellies"]
	editor.build_ui_data(prefs)
	var/mob/living/carbon/human/dummy/body = prefs.belly_setup_body
	var/datum/vore_look/panel = prefs.belly_setup_panel()
	var/datum/tgui/creator_window = allocate(/datum/tgui, lobby, prefs, "PreferencesMenu")
	set_vore_selected(body, body.vore_organs[2])

	TEST_ASSERT_EQUAL(editor.pass_to_panel(prefs, "set_attribute", list("attribute" = "b_del"), lobby, creator_window), PREF_UPDATE_ACCEPTED, "the delete button is accepted")
	var/datum/request/asked = SSrequests.open_for(lobby)
	TEST_ASSERT(istype(asked, /datum/prompt/choice/vore_delete_belly), "the delete confirmation is asked (got [asked?.type])")
	TEST_ASSERT_EQUAL(asked?.owner, creator_window, "for the creator's window the button was pressed in")
	var/datum/prompt/choice/vore_delete_belly/confirm = asked
	TEST_ASSERT_EQUAL(confirm?.panel, panel, "about the setup-mode panel")
	TEST_ASSERT_EQUAL(json_encode(belly_setup_test_names(body)), json_encode(list("Stomach", "Gut")), "nothing is deleted before the answer")
	request_answer(lobby, "Delete")
	TEST_ASSERT_EQUAL(json_encode(belly_setup_test_names(body)), json_encode(list("Stomach")), "answering Delete deletes the belly")
	TEST_ASSERT(panel.unsaved_changes, "and the edit is to be written")

	// The question ends with the window it belongs to.
	editor.pass_to_panel(prefs, "set_attribute", list("attribute" = "b_del"), lobby, creator_window)
	var/datum/request/second = SSrequests.open_for(lobby)
	TEST_ASSERT_NOTNULL(second, "a second confirmation is asked")
	qdel(creator_window)
	request_answer(lobby, "Delete")
	TEST_ASSERT_EQUAL(json_encode(belly_setup_test_names(body)), json_encode(list("Stomach")), "an answer after its window closed deletes nothing")
	prefs.belly_setup_end("test over")
	fdel(prefs.path)
	qdel(prefs, TRUE) // preferences refuse an unforced delete: this test owns its fixture

/// An edit made through the Bellies tab is on disk on the next tick with no save action, once for a burst of edits; the live body is untouched.
/datum/unit_test/belly_setup_tab_autosave

/datum/unit_test/belly_setup_tab_autosave/Run()
	test_driver_begin()
	var/datum/preferences/test_stub/prefs = palette_test_prefs()
	var/datum/vore_preferences/store = belly_setup_test_store(src)
	prefs.test_vore_store = store
	var/mob/new_player/lobby = allocate(/mob/new_player)
	var/mob/living/carbon/human/live = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	store.load_bellies_onto(live)
	var/datum/preference_editor/vore_bellies/editor = GLOB.preference_editors_by_key["vore_bellies"]
	editor.build_ui_data(prefs)
	var/datum/vore_look/panel = prefs.belly_setup_panel()
	fdel(store.path)

	TEST_ASSERT_EQUAL(editor.pass_to_panel(prefs, "newbelly", list("val" = "Crop"), lobby, null), PREF_UPDATE_ACCEPTED, "a new belly is accepted")
	TEST_ASSERT_EQUAL(editor.pass_to_panel(prefs, "newbelly", list("val" = "Maw"), lobby, null), PREF_UPDATE_ACCEPTED, "and a second in the same tick")
	TEST_ASSERT(!fexists(store.path), "nothing is written before the tick ends")
	test_time(1)
	TEST_ASSERT(fexists(store.path), "the slot's vore save is written with no save action")
	TEST_ASSERT(!panel.unsaved_changes, "the setup holds no edit left to write")
	TEST_ASSERT_EQUAL(json_encode(belly_setup_test_saved_names(src, store)), json_encode(list("Stomach", "Gut", "Crop", "Maw")), "with both edits")
	var/file_text = file2text(store.path)
	TEST_ASSERT(findtext(file_text, "Maw"), "on disk")
	TEST_ASSERT_EQUAL(json_encode(belly_setup_test_names(live)), json_encode(list("Stomach", "Gut")), "a live body loaded from the slot before is untouched")
	prefs.belly_setup_end("test over")
	fdel(prefs.path)
	qdel(prefs, TRUE) // preferences refuse an unforced delete: this test owns its fixture
	fdel(store.path)
	test_driver_end()
