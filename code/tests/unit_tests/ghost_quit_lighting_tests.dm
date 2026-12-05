// A ghost: Quit This Round (code/content/mob/dead/observer/free.dm, the escape menu's Quit round button) and the lighting a ghost made from a body carries.

/// A ghost that asks to quit the round and answers "Quit Round" frees its character's job and clears its role; "Cancel" changes nothing.
/datum/unit_test/ghost_quit_round_frees_job

/datum/unit_test/ghost_quit_round_frees_job/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/datum/mind/M = new("ghost_quit_round")
	M.set_assigned_role(JOB_MEDICAL_DOCTOR)
	M.transfer_to(H)
	var/mob/observer/dead/ghost = make(/mob/observer/dead, at = H, from_body = H)
	TEST_ASSERT_EQUAL(ghost.mind, M, "the ghost carries the character's mind")
	ghost.cleanup()
	var/datum/prompt/asked = SSrequests.open_for(ghost)
	TEST_ASSERT(istype(asked), "Quit This Round asks first")
	request_answer(ghost, "Cancel")
	TEST_ASSERT_EQUAL(M.assigned_role, JOB_MEDICAL_DOCTOR, "Cancel leaves the job as it was")
	ghost.cleanup()
	asked = SSrequests.open_for(ghost)
	TEST_ASSERT(istype(asked), "it asks again")
	request_answer(ghost, "Quit Round")
	TEST_ASSERT_NULL(M.assigned_role, "Quit Round clears the character's role")
	qdel(ghost)

/// The Quit round button is in a ghost's escape menu, runs the one verb, and is in no living mob's menu; the verb is in no verb tab.
/datum/unit_test/ghost_quit_round_in_escape_menu

/datum/unit_test/ghost_quit_round_in_escape_menu/Run()
	var/mob/observer/dead/ghost = allocate(/mob/observer/dead, run_loc_floor_bottom_left)
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/list/ghost_ids = escape_menu_button_ids(escape_menu_sections(ghost))
	TEST_ASSERT("quit_round" in ghost_ids, "a ghost's menu has Quit round")
	TEST_ASSERT(!("ghost" in ghost_ids), "and no Ghost button")
	TEST_ASSERT("leave_to_lobby" in ghost_ids, "and Leave to lobby")
	TEST_ASSERT(!("leave_to_lobby" in escape_menu_button_ids(escape_menu_sections(H))), "a living mob has no Leave to lobby")
	H.set_stat(DEAD)
	TEST_ASSERT("leave_to_lobby" in escape_menu_button_ids(escape_menu_sections(H)), "a dead body has it (Return to Menu works for the dead)")
	TEST_ASSERT(!verb_panel_listed(/mob/verb/abandon_mob), "Return to Menu is in no verb tab either")
	TEST_ASSERT(command_verb_names()["return-to-menu"], "its command is a verb that exists")
	TEST_ASSERT(!("quit_round" in escape_menu_button_ids(escape_menu_sections(H))), "a living mob's menu has none")
	TEST_ASSERT(!verb_panel_listed(/mob/observer/dead/verb/cleanup), "Quit This Round is in no verb tab: the escape menu is its one place")
	var/list/row = GLOB.escape_menu_targets["quit_round"]
	TEST_ASSERT(command_verb_names()[row["command"]], "its command [row["command"]] is a verb that exists")

/// A ghost made from a body takes the body's look and none of its lighting: no flat light, no emissive blocker or glow overlay, no render target
/// name of the body's, no colour, filter or vis_contents.
/datum/unit_test/ghost_from_body_carries_no_lighting

/datum/unit_test/ghost_from_body_carries_no_lighting/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	SSlighting.light_step(0, TRUE)
	client_flat_light_update(H)
	H.add_overlay(list(emissive_appearance('icons/mob/screen_gen.dmi', "x", alpha = 200)))
	TEST_ASSERT_NOTNULL(H.flat_light, "the body has a flat light")
	TEST_ASSERT_NOTNULL(H.render_target, "and a render target its flat light copies")
	var/body_flat = 0
	var/body_emissive = 0
	for(var/image/O as anything in H.overlays)
		if(O.plane == PLANE_CLIENT_FLAT)
			body_flat++
		if(O.plane == PLANE_EMISSIVE)
			body_emissive++
	TEST_ASSERT(body_flat > 0, "the body's overlays hold the flat silhouette")
	TEST_ASSERT(body_emissive > 0, "and an emissive overlay")
	var/mob/observer/dead/ghost = make(/mob/observer/dead, at = H, from_body = H)
	TEST_ASSERT_NULL(ghost.flat_light, "the ghost has no flat light")
	TEST_ASSERT(!registry_has(REGISTRY_CLIENT_FLAT_LIT, ghost), "it is not registered as flat lit")
	TEST_ASSERT_NULL(ghost.em_block, "it has no emissive blocker")
	TEST_ASSERT_NULL(ghost.render_target, "it does not carry the body's render target name")
	TEST_ASSERT_NULL(ghost.color, "its colour is untouched")
	TEST_ASSERT(!length(ghost.filters), "it has no filters")
	TEST_ASSERT(!length(ghost.vis_contents), "and no vis_contents")
	TEST_ASSERT_EQUAL(ghost.plane, PLANE_GHOSTS, "it is on the ghost plane")
	for(var/image/O as anything in ghost.overlays)
		TEST_ASSERT(O.plane != PLANE_CLIENT_FLAT, "no copied flat-light overlay")
		TEST_ASSERT(O.plane != PLANE_EMISSIVE, "no emissive blocker or glow overlay, copied or its own")
	qdel(ghost)

/// No client ever draws the lighting planes' content directly: each is a hidden ("*") render target at full alpha that only the lighting master reads, so
/// hiding the lighting master (a ghost, lighting off) leaves them hidden too: set_visibility() is only ever called on the masters a mob toggles.
/datum/unit_test/client_lighting_planes_stay_hidden

/datum/unit_test/client_lighting_planes_stay_hidden/Run()
	for(var/path in list(/atom/movable/screen/plane_master/client_visible, /atom/movable/screen/plane_master/client_walls, /atom/movable/screen/plane_master/client_spread, /atom/movable/screen/plane_master/client_floor, /atom/movable/screen/plane_master/client_flat, /atom/movable/screen/plane_master/emissive))
		var/atom/movable/screen/plane_master/PM = new path
		TEST_ASSERT(copytext(PM.render_target, 1, 2) == "*", "[path]: render target [PM.render_target] is hidden")
		TEST_ASSERT_EQUAL(PM.alpha, 255, "[path]: drawn into its target")
		TEST_ASSERT(!PM.invis_toggle, "[path]: not toggled by visibility")
		qdel(PM)

/// Quit This Round answered through its real window, as a ghost presses it: the window's "choose" op runs for the observer, hands the answer
/// to the prompt and the job is freed. (The earlier test answered the request directly and skipped the window.)
/datum/unit_test/ghost_quit_round_window_answers

/datum/unit_test/ghost_quit_round_window_answers/Run()
	test_driver_begin()
	defer_cleanup(null, GLOBAL_PROC_REF(test_driver_end))
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/datum/mind/M = new("ghost_quit_window")
	M.set_assigned_role(JOB_MEDICAL_DOCTOR)
	M.transfer_to(H)
	var/mob/observer/dead/ghost = make(/mob/observer/dead, at = H, from_body = H)
	ghost.cleanup()
	var/datum/prompt/P = SSrequests.open_for(ghost)
	TEST_ASSERT(istype(P), "Quit This Round asks first")
	var/datum/shown = P.present(ghost)
	TEST_ASSERT_NOTNULL(shown, "the prompt has a window for the ghost")
	rel_set(P, nameof(P.window), shown)
	var/datum/tgui/ui = new(ghost, shown, "HcTest")
	ui.status = STATUS_INTERACTIVE
	ui.set_state(GLOB.tgui_always_state)
	SStgui.on_open(ui)
	test_time(2 SECONDS)
	TEST_ASSERT(P.is_open(), "the prompt is still open two seconds on")
	TEST_ASSERT(!ui.closing && !QDELETED(ui), "and its window is still open ([ui.status])")
	var/datum/op_result/R = test_ui(ghost, shown, "choose", list("choice" = "Quit Round"))
	test_time(0.1 SECONDS)
	TEST_ASSERT_EQUAL(P.outcome, REQ_ANSWERED, "pressing Quit Round in the window answers the prompt ([R?.outcome] [R?.reason])")
	TEST_ASSERT_NULL(M.assigned_role, "and the job is freed")
	qdel(ghost)

/// A player who ghosts keeps their character's mind and job on the ghost, so Return to Menu asks about quitting the round first and Quit This Round
/// has a job to free (the ghost is made by ghostize(), the real path of the Ghost verb).
/datum/unit_test/ghostize_keeps_mind_and_job

/datum/unit_test/ghostize_keeps_mind_and_job/Run()
	test_driver_begin()
	defer_cleanup(null, GLOBAL_PROC_REF(test_driver_end))
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/datum/mind/M = new("ghostize_mind")
	M.set_assigned_role(JOB_SITE_MANAGER)
	M.transfer_to(H)
	bind_player(H, "ghostizetest")
	TEST_ASSERT_EQUAL(H.mind, M, "the body has the mind")
	var/mob/observer/dead/ghost = H.ghostize(0)
	TEST_ASSERT(istype(ghost), "ghostize makes a ghost for a keyed body")
	TEST_ASSERT_EQUAL(ghost.mind, M, "the ghost has the character's mind")
	TEST_ASSERT_EQUAL(M.assigned_role, JOB_SITE_MANAGER, "and the mind still has its job")
	STAMP(ghost, timeofdeath, CLOCK_WORLD)
	ghost.abandon_mob()
	var/datum/prompt/first = SSrequests.open_for(ghost)
	TEST_ASSERT(istype(first, /datum/prompt/choice/abandon_mob), "Return to Menu asks first")
	request_answer(ghost, "Yes, leave")
	test_time(0.1 SECONDS)
	TEST_ASSERT(istype(SSrequests.open_for(ghost), /datum/prompt/choice/abandon_mob/quit_round), "and then asks whether to quit the round, as the character has a job")
	request_answer(ghost, null, REQ_CANCELLED)
	qdel(ghost)
	bind_player(H, null)
