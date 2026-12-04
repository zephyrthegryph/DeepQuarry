// Praying and changing robotic eye colour are abilities (the Abilities tab's General section, no hotkey), not verb-tab entries; Ghost and OOC
// Escape are hidden verbs the escape menu runs by name (code/content/client/escape_menu.dm); the key list printed to chat is gone.

/// Praying is the General-section ability "pray", with no hotkey, and the old Pray verb is gone; the prayer goes out and is logged.
/datum/unit_test/dq_pray_is_an_ability

/datum/unit_test/dq_pray_is_an_ability/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	H.sync_op_abilities()
	var/datum/action/op_ability/entry = dq_op_entry(H, "pray")
	TEST_ASSERT_NOTNULL(entry, "pray is one of the mob's abilities")
	TEST_ASSERT_EQUAL(entry?.ability_category, ABILITY_CATEGORY_GENERAL, "in the General section")
	TEST_ASSERT(!entry?.ability_bindable(), "it opts in to no hotkey")
	TEST_ASSERT_NULL(GLOB.keybindings[ABILITY_KEYBIND("pray")], "and has no keybinding row")
	var/list/names = dq_command_verb_names()
	TEST_ASSERT(!names["pray"], "the Pray verb is gone from the verb tabs")
	TEST_ASSERT_EQUAL(H.send_prayer("test prayer"), OP_OK, "a prayer is sent")

/// Robotic eyes bring the eye colour ability to their owner; organic eyes do not; the old verb is gone.
/datum/unit_test/dq_eye_color_is_an_ability

/datum/unit_test/dq_eye_color_is_an_ability/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	H.sync_op_abilities()
	TEST_ASSERT_NULL(dq_op_entry(H, "robotic_eyes.change_eye_color"), "organic eyes give no eye colour ability")
	var/obj/item/organ/internal/eyes/E = H.organ_in(O_EYES)
	TEST_ASSERT_NOTNULL(E, "the human has eyes")
	E.robotize()
	TEST_ASSERT(granted(H, robotic_eyes()), "robotic eyes grant the ability to their owner")
	H.sync_op_abilities()
	var/datum/action/op_ability/entry = dq_op_entry(H, "robotic_eyes.change_eye_color")
	TEST_ASSERT_NOTNULL(entry, "the eye colour is one of the owner's abilities")
	TEST_ASSERT_EQUAL(entry?.ability_category, ABILITY_CATEGORY_GENERAL, "in the General section")
	TEST_ASSERT(!entry?.ability_bindable(), "it opts in to no hotkey")
	E.apply_eye_color("#12ab34")
	TEST_ASSERT_EQUAL(lowertext(H.looks.eyes_color), "#12ab34", "picking a colour sets the owner's eyes")
	TEST_ASSERT_EQUAL(lowertext(E.eye_rgb()), "#12ab34", "and the organ's own colour")
	TEST_ASSERT(!verb_panel_listed(/obj/item/organ/internal/eyes/proc/change_eye_color), "the eye colour prompt is no verb-tab entry")

/// Ghost and OOC Escape are not in any verb tab, still run by name (from the escape menu); the printed key list is gone.
/datum/unit_test/dq_status_quick_verbs_hidden

/datum/unit_test/dq_status_quick_verbs_hidden/Run()
	TEST_ASSERT(!verb_panel_listed(/mob/living/verb/ghost), "Ghost is not listed in a verb tab")
	TEST_ASSERT(!verb_panel_listed(/mob/living/proc/escapeOOC), "OOC Escape is not listed in a verb tab")
	var/list/names = dq_command_verb_names()
	TEST_ASSERT(names["ghost"], "the ghost command still exists")
	TEST_ASSERT(names["ooc-escape"], "the ooc-escape command still exists")
	TEST_ASSERT(!names["hotkeys-help"], "the hotkey list printed to chat is gone")
	for(var/command in list("keybindings", "station-wiki", "request-help"))
		TEST_ASSERT(names[command], "the escape menu's [command] command exists")

// ---- The Abilities tab's buttons run what they name; item abilities live in the item's Inspect tab ----

/// A power of the mob's own that counts its uses, for the tab's click test.
/datum/action/innate/dq_test_counting_power
	name = "Counting power"
	var/ran = 0

/datum/action/innate/dq_test_counting_power/Activate()
	ran++

/// An item whose one (legacy) item action counts its uses; the action opts in to no hotkey, so it is in the item's Inspect tab only.
/obj/item/dq_action_probe
	name = "action probe"
	var/clicked = 0

CAPABILITIES(/obj/item/dq_action_probe)
	configure(item_rules(actions_types = list(/datum/action/item_action/dq_test_probe_toggle)))

/obj/item/dq_action_probe/ui_action_click(mob/user, actiontype)
	clicked++

/datum/action/item_action/dq_test_probe_toggle
	name = "Probe toggle"

/// What the page sends for a click on an ability: the "Abilities-Act" payload, through JSON as the browser sends it.
/datum/unit_test/proc/dq_tab_click_params(datum/action/entry)
	return json_decode(json_encode(list("act" = "use", "ref" = handle_text(handle_of(entry)))))

/// A click on an Abilities tab button runs the ability: an item action (the flashlight's, which opts in to a hotkey and so is in the tab) and a power of
/// the mob's own, by the message the page sends (a handle as JSON text), as many times as it is pressed.
/datum/unit_test/dq_ability_tab_click_runs_ability

/datum/unit_test/dq_ability_tab_click_runs_ability/Run()
	test_driver_begin()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/obj/item/flashlight/F = allocate(/obj/item/flashlight, run_loc_floor_bottom_left)
	TEST_ASSERT(H.put_in_r_hand(F), "the human holds the flashlight")
	var/datum/action/item_action/flash_entry = null
	for(var/datum/action/item_action/held in ordered_abilities(H))
		flash_entry = held
	TEST_ASSERT_NOTNULL(flash_entry, "the flashlight's action is on the tab (it opts in to a hotkey)")
	TEST_ASSERT(H.ability_tab_message("use", dq_tab_click_params(flash_entry)), "the click is accepted")
	TEST_ASSERT_EQUAL(F.on, TRUE, "and switched the flashlight on")
	STATE_SET(H, cooldowns, next_click, 0)
	var/datum/action/innate/dq_test_counting_power/power = allocate(/datum/action/innate/dq_test_counting_power)
	power.Grant(H)
	TEST_ASSERT(H.ability_tab_message("use", dq_tab_click_params(power)), "a power of the mob's own takes the click")
	TEST_ASSERT_EQUAL(power.ran, 1, "and ran")
	STATE_SET(H, cooldowns, next_click, 0)
	TEST_ASSERT(H.ability_tab_message("use", dq_tab_click_params(power)), "the second press")
	TEST_ASSERT_EQUAL(power.ran, 2, "pressed again, it ran again (through Trigger, as the button does)")
	STATE_SET(H, cooldowns, next_click, 0)
	TEST_ASSERT(!H.ability_tab_message("use", list("act" = "use", "ref" = "not a handle")), "a ref that names nothing does nothing")
	TEST_ASSERT(!H.ability_tab_message("use", null), "nor does a message with no parameters")
	test_driver_end()

/// A carried item's abilities (an item action, a button op, a jumpsuit's suit sensors) are not in the Abilities tab unless they opt in to a hotkey: they
/// are rows of the item's Inspect tab, which runs an item action as the tab would have.
/datum/unit_test/dq_item_abilities_are_in_the_inspect_tab

/datum/unit_test/dq_item_abilities_are_in_the_inspect_tab/Run()
	test_driver_begin()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/other = allocate(/mob/living/carbon/human, T)
	var/obj/item/dq_action_probe/probe = allocate(/obj/item/dq_action_probe, T)
	var/obj/item/dq_button_probe/button_probe = allocate(/obj/item/dq_button_probe, T)
	var/obj/item/clothing/under/color/grey/uniform = allocate(/obj/item/clothing/under/color/grey, T)
	TEST_ASSERT(H.equip_to_slot(uniform, SLOT_ID_UNIFORM), "the human wears a jumpsuit")
	TEST_ASSERT(H.put_in_r_hand(probe), "and holds the action probe")
	TEST_ASSERT(H.put_in_l_hand(button_probe), "and the button probe")
	H.sync_op_abilities()
	var/datum/action/item_action/entry = null
	for(var/datum/action/item_action/held in H.actions)
		if(held.action_target() == probe)
			entry = held
	TEST_ASSERT_NOTNULL(entry, "the probe gave its action")
	TEST_ASSERT_NOTNULL(dq_op_entry(H, "probe_button", button_probe), "the button probe is an ability entry of the mob (its Inspect row runs the same op)")
	TEST_ASSERT_NOTNULL(dq_op_entry(H, "under_toggle_verb", uniform), "so is the jumpsuit's suit sensors toggle")
	// None of them is on the Abilities tab: they opt in to no hotkey.
	TEST_ASSERT(!(entry in ordered_abilities(H)), "the item action is not in the Abilities tab")
	TEST_ASSERT_NULL(dq_op_entry_in_tab(H, "probe_button", button_probe), "nor is the button op of an item")
	TEST_ASSERT_NULL(dq_op_entry_in_tab(H, "under_toggle_verb", uniform), "nor is Toggle Suit Sensors")
	for(var/list/row as anything in ability_panel_data(H)["abilities"])
		TEST_ASSERT(row["ref"] != handle_text(handle_of(entry)), "the tab's data does not carry the item action")
		TEST_ASSERT(!findtext("[row["name"]]", "Suit Sensors"), "nor the suit sensors")
	TEST_ASSERT(!(entry in bindable_abilities(H)), "and it holds no hotkey slot")
	// In the item's Inspect tab, as rows of its Actions list.
	var/list/probe_data = inspect_actions_data(H, probe, FALSE)
	var/item_id = inspect_item_action_id(entry)
	var/list/row = dq_inspect_row(probe_data["available"], item_id)
	TEST_ASSERT_NOTNULL(row, "the action is a row of the probe's Inspect actions")
	TEST_ASSERT_EQUAL(row["name"], "Probe toggle", "named as the action is")
	TEST_ASSERT_NOTNULL(dq_inspect_row(inspect_panel_data(H, probe, null, null)["ops"], item_id), "and of the panel's list the tab shows")
	TEST_ASSERT_NOTNULL(dq_inspect_row(inspect_actions_data(H, button_probe, FALSE)["available"], "probe_button"), "the button op is a row of its item's Inspect actions")
	TEST_ASSERT_NOTNULL(dq_inspect_row(inspect_actions_data(H, uniform, FALSE)["available"], "under_toggle_verb"), "Toggle Suit Sensors is a row of the jumpsuit's Inspect actions")
	// Picking the row runs the action.
	TEST_ASSERT_EQUAL(inspect_item_action_named(H, probe, item_id), entry, "the row's id names the action")
	TEST_ASSERT(H.use_ability_entry(inspect_item_action_named(H, probe, item_id), "inspect"), "picking it runs it")
	TEST_ASSERT_EQUAL(probe.clicked, 1, "the item's action ran")
	TEST_ASSERT_NULL(inspect_item_action_named(other, probe, item_id), "another mob's pick of the id names nothing")
	TEST_ASSERT_NULL(inspect_item_action_named(H, button_probe, item_id), "nor does the id on another item")
	// What the player cannot do now is greyed with the reason.
	H.set_stat(UNCONSCIOUS)
	var/list/blocked_row = dq_inspect_row(inspect_actions_data(H, probe, FALSE)["blocked"], item_id)
	TEST_ASSERT_NOTNULL(blocked_row, "an unconscious human's row is greyed")
	TEST_ASSERT(istext(blocked_row?["reason"]) && length(blocked_row["reason"]), "with the reason")
	H.set_stat(CONSCIOUS)
	// Dropped, the item's action and its rows go.
	H.drop_from_inventory(probe, T)
	TEST_ASSERT_NULL(dq_inspect_row(inspect_actions_data(H, probe, FALSE)["available"], item_id), "dropped, the probe has no action row for the human")
	test_driver_end()

/// An item with a hotkey (the flashlight) is still on the tab, with its slot number: a number key that is not seen is of no use.
/datum/unit_test/dq_hotkey_item_ability_stays_on_the_tab

/datum/unit_test/dq_hotkey_item_ability_stays_on_the_tab/Run()
	test_driver_begin()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/obj/item/flashlight/F = allocate(/obj/item/flashlight, run_loc_floor_bottom_left)
	TEST_ASSERT(H.put_in_r_hand(F), "the human holds the flashlight")
	var/found = FALSE
	for(var/list/row as anything in ability_panel_data(H)["abilities"])
		if(row["name"] == "Toggle Flashlight")
			found = TRUE
			TEST_ASSERT_NOTNULL(row["slot"], "it carries its hotkey slot")
	TEST_ASSERT(found, "the flashlight toggle is on the tab")
	test_driver_end()

/// The op entry of `M` for `key` acting for `source` that is on the Abilities tab, or null.
/datum/unit_test/proc/dq_op_entry_in_tab(mob/M, key, datum/source)
	var/datum/action/op_ability/entry = dq_op_entry(M, key, source)
	return (entry && (entry in ordered_abilities(M))) ? entry : null
