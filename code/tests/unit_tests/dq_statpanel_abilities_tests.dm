// The stat panel's Status line for a custom event, and the Abilities tab's two rules: it lists only the item actions the player can do now, and
// only an ability that opts in has a hotkey (code/content/client/statpanel_service.dm, code/content/abilities/, code/content/keybindings/abilities.dm).

/// A power that does not opt in to a hotkey (the default), for the hotkey tests.
/datum/action/innate/dq_test_plain_power
	name = "Plain power"

/// A power that opts in to a hotkey.
/datum/action/innate/dq_test_hotkey_power
	name = "Hotkey power"
	ability_hotkey = TRUE

/datum/unit_test/dq_statpanel_abilities
	abstract_type = /datum/unit_test/dq_statpanel_abilities

/datum/unit_test/dq_statpanel_abilities/Run()
	test_driver_begin()
	run_gate()
	test_driver_end()

/datum/unit_test/dq_statpanel_abilities/proc/run_gate()
	return

/// The first ability of `user` of this type, or null.
/datum/unit_test/dq_statpanel_abilities/proc/ability_of(mob/user, type)
	for(var/datum/action/entry as anything in ordered_abilities(user))
		if(istype(entry, type))
			return entry
	return null

/// The Status tab has a Custom Event line while an admin has set one, and no line (no placeholder) otherwise.
/datum/unit_test/dq_statpanel_abilities/custom_event_line

/datum/unit_test/dq_statpanel_abilities/custom_event_line/run_gate()
	var/previous = GLOB.custom_event_msg
	var/previous_data = SSstatpanels.global_data
	GLOB.custom_event_msg = null
	TEST_ASSERT_NULL(SSstatpanels.custom_event_status_line(), "no event: no line")
	SSstatpanels.global_data = null
	SSstatpanels.refresh_tabs(0)
	TEST_ASSERT(!dq_has_event_line(SSstatpanels.global_data), "the Status tab has no Custom Event line without an event: [json_encode(SSstatpanels.global_data)]")
	GLOB.custom_event_msg = ""
	TEST_ASSERT_NULL(SSstatpanels.custom_event_status_line(), "an empty message is no event")
	GLOB.custom_event_msg = "   "
	TEST_ASSERT_NULL(SSstatpanels.custom_event_status_line(), "a blank message is no event")
	GLOB.custom_event_msg = "Pirate night, be nice"
	SSstatpanels.global_data = null
	SSstatpanels.refresh_tabs(0)
	TEST_ASSERT(dq_has_event_line(SSstatpanels.global_data), "the Status tab shows the event once one is set: [json_encode(SSstatpanels.global_data)]")
	TEST_ASSERT_EQUAL(SSstatpanels.custom_event_status_line(), "Custom Event: Pirate night, be nice", "the line names the event and carries its text")
	GLOB.custom_event_msg = previous
	SSstatpanels.global_data = previous_data

/datum/unit_test/dq_statpanel_abilities/proc/dq_has_event_line(list/lines)
	for(var/line in lines)
		if(findtext("[line]", "Custom Event"))
			return TRUE
	return FALSE

/// An item action the player cannot do now is not listed, not numbered and not in the order; it is listed again when they can.
/datum/unit_test/dq_statpanel_abilities/unavailable_item_action_not_listed

/datum/unit_test/dq_statpanel_abilities/unavailable_item_action_not_listed/run_gate()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	var/obj/item/flashlight/F = allocate(/obj/item/flashlight, test_floor())
	TEST_ASSERT(H.put_in_r_hand(F), "the human takes the flashlight")
	var/datum/action/entry = null
	for(var/datum/action/held in H.actions)
		if(istype(held, /datum/action/item_action/toggle_flashlight))
			entry = held
	TEST_ASSERT_NOTNULL(entry, "the flashlight gives its action")
	TEST_ASSERT_NOTNULL(ability_of(H, /datum/action/item_action/toggle_flashlight), "a conscious human sees it listed")
	H.set_stat(UNCONSCIOUS)
	TEST_ASSERT(!entry.IsAvailable(), "an unconscious human cannot use it (the action's own check)")
	TEST_ASSERT_NULL(ability_of(H, /datum/action/item_action/toggle_flashlight), "so it is not listed")
	for(var/list/row as anything in ability_panel_data(H)["abilities"])
		TEST_ASSERT(row["ref"] != handle_text(handle_of(entry)), "nor sent to the tab")
	TEST_ASSERT(!(entry in bindable_abilities(H)), "and it holds no hotkey slot")
	TEST_ASSERT_NULL(ability_order_from_refs(H, list(handle_text(handle_of(entry)))), "nor can it be part of a reorder")
	H.set_stat(CONSCIOUS)
	TEST_ASSERT_NOTNULL(ability_of(H, /datum/action/item_action/toggle_flashlight), "conscious again, it is listed again")

/// Only an ability that opts in can be bound: the slots go to the opted-in ones, and a dedicated key exists only for an opted-in op.
/datum/unit_test/dq_statpanel_abilities/only_opted_in_abilities_are_bindable

/datum/unit_test/dq_statpanel_abilities/only_opted_in_abilities_are_bindable/run_gate()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	var/datum/action/innate/dq_test_plain_power/plain = allocate(/datum/action/innate/dq_test_plain_power)
	var/datum/action/innate/dq_test_hotkey_power/opted = allocate(/datum/action/innate/dq_test_hotkey_power)
	plain.Grant(H) // gained first: it would stand in slot 1 if every ability had a slot
	opted.Grant(H)
	TEST_ASSERT(!plain.ability_bindable(), "an ability that does not opt in is not bindable")
	TEST_ASSERT(opted.ability_bindable(), "one that opts in is")
	TEST_ASSERT_EQUAL(ability_in_slot(H, 1), opted, "the first hotkey slot is the first ability that opts in")
	TEST_ASSERT_NULL(ability_in_slot(H, 2), "the plain ability has no slot after it either")
	var/list/rows = ability_panel_data(H)["abilities"]
	for(var/list/row as anything in rows)
		if(row["ref"] == handle_text(handle_of(plain)))
			TEST_ASSERT_NULL(row["slot"], "the tab shows no hotkey slot for it")
		if(row["ref"] == handle_text(handle_of(opted)))
			TEST_ASSERT_EQUAL(row["slot"], 1, "and slot 1 for the opted-in one")
	STATE_SET(H, cooldowns, next_click, 0)
	TEST_ASSERT(H.use_ability_slot(1), "the slot's key uses the opted-in ability")
	// An op ability opts in with a registered keybinding (or hotkey = TRUE); a carried item's button op that says neither is on the tab but not bindable.
	var/obj/item/dq_button_probe/probe = allocate(/obj/item/dq_button_probe, test_floor())
	TEST_ASSERT(H.put_in_hands(probe), "the human holds the probe")
	var/datum/action/op_ability/probe_entry = null
	for(var/datum/action/op_ability/entry in H.actions)
		if(entry.op_key == "probe_button")
			probe_entry = entry
	TEST_ASSERT_NOTNULL(probe_entry, "the probe's button op is an ability")
	TEST_ASSERT(!probe_entry.ability_bindable(), "an op with no bind and no hotkey is not bindable")
	var/datum/shadekin/SK = H.add_shadekin(/datum/shadekin/full)
	TEST_ASSERT_NOTNULL(SK, "the human becomes a shadekin")
	var/datum/action/op_ability/phase = null
	for(var/datum/action/op_ability/entry in H.actions)
		if(entry.op_key == ABILITY_ID_SHADEKIN_PHASE_SHIFT)
			phase = entry
	TEST_ASSERT_NOTNULL(phase, "the shadekin has phase shift")
	TEST_ASSERT(phase.ability_bindable(), "phase shift opts in (it names a keybinding that exists)")
	TEST_ASSERT_NOTNULL(GLOB.keybindings[ABILITY_KEYBIND("shadekin_phase_shift")], "so it has a dedicated key to bind")
	TEST_ASSERT_NULL(GLOB.keybindings[ABILITY_KEYBIND("pick_eye_color")], "an ability that does not opt in has no key to bind")
	TEST_ASSERT_NULL(GLOB.keybindings[ABILITY_KEYBIND("toggle_underwear")], "nor another one that is not worth a key")
	// A saved key for an ability that no longer opts in is dropped on load, quietly; one that still does is kept.
	var/list/saved = list(KEYBIND_PROFILE_DEFAULT = list(ABILITY_KEYBIND("pick_eye_color") = list("F5"), ABILITY_KEYBIND("shadekin_phase_shift") = list("F6")))
	var/list/clean = sanitize_keybinding_overrides(saved)
	var/list/kept = clean?[KEYBIND_PROFILE_DEFAULT]
	TEST_ASSERT_NOTNULL(kept, "the opted-in ability's key survives")
	TEST_ASSERT(!(ABILITY_KEYBIND("pick_eye_color") in kept), "the one that no longer opts in is dropped")
	TEST_ASSERT(ABILITY_KEYBIND("shadekin_phase_shift") in kept, "the opted-in one is kept")
