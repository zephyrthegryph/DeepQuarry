// The inputs that replace the right-click interaction menu (doc: the menu removal plan, phases 1 and 2): the Inspect tab's Actions list
// (code/content/examine/inspect_actions.dm), a carried item's, a ridden vehicle's and a piloted exosuit's button ops as abilities
// (code/content/abilities/op_ability.dm), Alt + right click reaching ops (rotatable()'s turn) and the toggle/open/eject category keys.

/// A target whose ops each show one thing the Actions list does: an open pick, an Alt-click, a keybound op, a toggle and an eject intent.
/obj/fixture_actions_probe
	name = "actions probe"
	var/opened = 0
	var/toggled = 0
	var/ejected = 0

CAPABILITIES(/obj/fixture_actions_probe)
	op("probe_open", menu(), label("Open probe"), then(PROC_REF(probe_opened)))
	op("probe_bound", menu(bind = ABILITY_SLOT_KEYBIND(1)), label("Bound probe"), then(PROC_REF(probe_opened)))
	op("probe_toggle", hand(), ungated(), answers(INTENT_TOGGLE), label("Toggle probe"), then(PROC_REF(probe_toggled)))
	op("probe_eject", hand(), ungated(), answers(INTENT_EJECT), label("Eject probe"), then(PROC_REF(probe_ejected)))

/obj/fixture_actions_probe/proc/probe_opened(datum/act/op/A) as num
	opened++
	return OP_OK

/obj/fixture_actions_probe/proc/probe_toggled(datum/act/op/A) as num
	toggled++
	return OP_OK

/obj/fixture_actions_probe/proc/probe_ejected(datum/act/op/A) as num
	ejected++
	return OP_OK

/// An item with one button op: carried, it is its holder's ability.
/obj/item/fixture_button_probe
	name = "button probe"
	var/used = 0

CAPABILITIES(/obj/item/fixture_button_probe)
	op("probe_button", menu(button = "Probe button"), label("Probe button"), then(PROC_REF(probe_used)))

/obj/item/fixture_button_probe/proc/probe_used(datum/act/op/A) as num
	used++
	return OP_OK

/// The row of `id` in Inspect action rows, or null.
/proc/inspect_row(list/rows, id as text) as /list
	for(var/list/row as anything in rows)
		if(row["id"] == id)
			return row
	return null

/// The op ability entry of `mob` for op `key` acting for `source` (null: its own), or null.
/proc/op_entry(mob/M, key as text, datum/source = null) as /datum/action/op_ability
	for(var/datum/action/op_ability/entry in M.actions)
		if(entry.op_key == key && entry.action_target() == source)
			return entry
	return null

/datum/unit_test/menu_removal
	abstract_type = /datum/unit_test/menu_removal

/datum/unit_test/menu_removal/Run()
	test_driver_begin()
	run_gate()
	test_driver_end()

/datum/unit_test/menu_removal/proc/run_gate() as null
	return

/// The Actions list: an open op is a button, a refused one is greyed with the reason, a construction step reads "needs a <tool>", each row names
/// its shortcuts, and the rows a requirement hid are for staff alone.
/datum/unit_test/menu_removal/inspect_actions_list

/datum/unit_test/menu_removal/inspect_actions_list/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/fixture_actions_probe/probe = allocate(/obj/fixture_actions_probe, T)
	var/obj/fixture_menu_probe/menu_probe = allocate(/obj/fixture_menu_probe, T)
	var/list/data = inspect_panel_data(H, probe, list(), list())
	var/list/rows = data["ops"]
	var/list/open = inspect_row(rows, "probe_open")
	TEST_ASSERT(open && open["enabled"], "an open op is an available row: [json_encode(rows)]")
	TEST_ASSERT_EQUAL(open["name"], "Open probe", "named by its label")
	var/list/toggle = inspect_row(rows, "probe_toggle")
	TEST_ASSERT(toggle && ("Alt-click" in toggle["keys"]), "the op an Alt-click runs names Alt-click: [json_encode(toggle)]")
	var/list/bound = inspect_row(rows, "probe_bound")
	var/datum/keybinding/slot_binding = GLOB.keybindings[ABILITY_SLOT_KEYBIND(1)]
	var/list/slot_keys = keybinding_keys(slot_binding, H.keybind_profile(), null)
	TEST_ASSERT(length(slot_keys), "the slot keybinding has a default key")
	TEST_ASSERT(bound && (slot_keys[1] in bound["keys"]), "an op's own keybinding is its shortcut: [json_encode(bound)]")
	TEST_ASSERT_NULL(data["hidden"], "a player gets no hidden rows")
	// The menu probe: a state refusal greyed with its reason, the welding step's hint, the kind-only op hidden but for staff.
	var/list/menu_rows = inspect_action_rows(H, menu_probe)
	var/list/state = inspect_row(menu_rows, "probe_state")
	TEST_ASSERT(state && !state["enabled"] && length(state["reason"]), "a refused op is greyed with the reason: [json_encode(state)]")
	var/list/hinted = inspect_row(menu_rows, "probe_hinted")
	TEST_ASSERT(hinted && !hinted["enabled"] && findtext(hinted["reason"], "welder"), "a construction step names the tool it needs: [json_encode(hinted)]")
	TEST_ASSERT_NULL(inspect_row(menu_rows, "probe_kind"), "an op for another kind of actor is not a row")
	TEST_ASSERT_NULL(inspect_actions_data(H, menu_probe)["hidden"], "a mob with no staff client gets no hidden view")
	var/list/staff_view = inspect_actions_data(H, menu_probe, staff = TRUE)["hidden"]
	var/found_hidden = FALSE
	for(var/list/row as anything in staff_view)
		if(row["id"] == "probe_kind")
			found_hidden = TRUE
			TEST_ASSERT_EQUAL(row["hidden_by"], "req_actor_kind", "the staff view names the requirement")
	TEST_ASSERT(found_hidden, "staff see the hidden row: [json_encode(staff_view)]")
	// Picking a row runs the op on the target, as the Inspect tab's button does.
	TEST_ASSERT(run_chosen_op(H, probe, "probe_open"), "the picked op runs")
	TEST_ASSERT_EQUAL(probe.opened, 1, "on the inspected thing")

/// A human's medical ops are buttons of the body section: the dislocated joint's chip relocates it, and they are not repeated in the Actions list.
/datum/unit_test/menu_removal/inspect_body_ops

/datum/unit_test/menu_removal/inspect_body_ops/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/viewer = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/subject = allocate(/mob/living/carbon/human, T)
	var/obj/item/organ/external/arm = subject.get_organ(BP_L_ARM)
	arm.dislocate()
	TEST_ASSERT_EQUAL(arm.dislocated, 1, "the arm is out of its joint")
	var/list/data = inspect_panel_data(viewer, subject, list(), list())
	TEST_ASSERT(inspect_row(data["body_ops"], "relocate_joint_menu"), "relocating the joint is a body op: [json_encode(data["body_ops"])]")
	TEST_ASSERT(inspect_row(data["body_ops"], "check_pulse"), "so is checking the pulse")
	TEST_ASSERT_NULL(inspect_row(data["body_ops"], "loosen_tourniquet_pick"), "no removal without a tourniquet")
	TEST_ASSERT(inspect_row(data["body_ops"], "examine_part"), "a selected part can be examined")
	TEST_ASSERT(inspect_row(data["body_ops"], "palpate_part"), "an exposed part can be palpated")
	var/list/self_panel = inspect_panel_data(viewer, viewer, list(), list())
	TEST_ASSERT_NULL(inspect_row(self_panel["body_ops"], "examine_part"), "self exam belongs on the health doll")
	for(var/datum/op_index/index as anything in op_indexes_of(viewer))
		for(var/key in op_index_buttons(index))
			TEST_ASSERT_NULL(inspect_row(self_panel["ops"], key), "own action duplicated in Inspect")
	TEST_ASSERT_NULL(inspect_row(data["ops"], "relocate_joint_menu"), "and not an action of the list as well")
	var/chip_op = null
	for(var/list/chip as anything in data["body"])
		if(chip["state"] == "DISLOCATED")
			chip_op = chip["op"]
	TEST_ASSERT_EQUAL(chip_op, "relocate_joint_menu", "the dislocated chip is the relocation's button")

/// A carried item's button op is its holder's ability (Items), acting on the item, for as long as it is carried.
/datum/unit_test/menu_removal/carried_item_button

/datum/unit_test/menu_removal/carried_item_button/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/fixture_button_probe/probe = allocate(/obj/item/fixture_button_probe, T)
	TEST_ASSERT_NULL(op_entry(H, "probe_button", probe), "an item on the floor gives no ability")
	TEST_ASSERT(H.put_in_hands(probe), "the human picks the probe up")
	var/datum/action/op_ability/entry = op_entry(H, "probe_button", probe)
	TEST_ASSERT_NOTNULL(entry, "held, its button op is an ability")
	var/list/row = ability_entry_data(entry, 1)
	TEST_ASSERT_EQUAL(row["category"], ABILITY_CATEGORY_ITEMS, "in the Items section")
	TEST_ASSERT_EQUAL(row["name"], "Probe button", "named by its button")
	TEST_ASSERT_NULL(row["refusal"], "and usable")
	TEST_ASSERT(entry.Trigger(), "using it performs the op")
	TEST_ASSERT_EQUAL(probe.used, 1, "on the item")
	H.swap_hand()
	TEST_ASSERT_EQUAL(op_entry(H, "probe_button", probe), entry, "a hand swap keeps the entry")
	H.drop_from_inventory(probe, T)
	TEST_ASSERT_NULL(op_entry(H, "probe_button", probe), "dropped, the ability goes")
	TEST_ASSERT(QDELETED(entry), "and its entry is ended")
	TEST_ASSERT(H.put_in_hands(probe), "picked up again")
	TEST_ASSERT_NOTNULL(op_entry(H, "probe_button", probe), "the ability comes back")

/// Alt + right click turns a rotatable thing clockwise (a flip-only one around), through the inbox and through the adapter's action.
/datum/unit_test/menu_removal/alt_right_click_rotates

/datum/unit_test/menu_removal/alt_right_click_rotates/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	TEST_ASSERT_EQUAL(op_gesture_of_params("icon-x=5;icon-y=5;right=1;alt=1;button=right"), GESTURE_ALT_RIGHT, "a player's alt + right click is the gesture")
	TEST_ASSERT_NULL(op_gesture_of_params("icon-x=5;icon-y=5;right=1;button=right"), "a plain right click is still not an op gesture")
	var/obj/structure/closet/crate/crate = allocate(/obj/structure/closet/crate, T)
	var/start = crate.dir
	var/datum/op_result/result = test_click(H, crate, null, GESTURE_ALT_RIGHT)
	TEST_ASSERT(result && result.outcome == ACT_COMMITTED, "the alt + right click ran an op")
	TEST_ASSERT_EQUAL(crate.dir, turn(start, 270), "the crate turned clockwise")
	var/datum/input_adapter/adapter = H.input_adapter()
	adapter.perform(H, crate, INPUT_ACTION_ALTERNATE_SECONDARY, list("right" = "1", "alt" = "1"), "right=1;alt=1")
	TEST_ASSERT_EQUAL(crate.dir, turn(start, 180), "the adapter's secondary alternate turns it again")
	TEST_ASSERT(findtext(screentip_for(H, crate, null, GESTURE_ALT_RIGHT), "Alt+right-click"), "the screentip names the gesture")
	var/list/rows = inspect_action_rows(H, crate)
	var/list/clockwise = null
	for(var/list/row as anything in rows)
		if(findtext(row["id"], "clockwise") && !findtext(row["id"], "counter"))
			clockwise = row
	TEST_ASSERT(clockwise && ("Alt+right-click" in clockwise["keys"]), "the Actions list names the shortcut: [json_encode(clockwise)]")
	var/obj/item/bedsheet/sheet = allocate(/obj/item/bedsheet, T)
	var/sheet_start = sheet.dir
	test_click(H, sheet, null, GESTURE_ALT_RIGHT)
	TEST_ASSERT_EQUAL(sheet.dir, turn(sheet_start, 180), "a flip-only thing turns around")

/// The toggle and eject category keys run the op of their one alternate intent; a category no op answers does nothing.
/datum/unit_test/menu_removal/category_keys

/datum/unit_test/menu_removal/category_keys/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/fixture_actions_probe/probe = allocate(/obj/fixture_actions_probe, T)
	TEST_ASSERT(try_interaction_category(H, probe, INTERACTION_CAT_TOGGLE), "the toggle key runs an op")
	TEST_ASSERT_EQUAL(probe.toggled, 1, "the toggle")
	TEST_ASSERT_EQUAL(probe.ejected, 0, "not the eject")
	TEST_ASSERT(try_interaction_category(H, probe, INTERACTION_CAT_EJECT), "the eject key runs an op")
	TEST_ASSERT_EQUAL(probe.ejected, 1, "the eject")
	TEST_ASSERT_EQUAL(probe.toggled, 1, "not the toggle again")
	TEST_ASSERT(!try_interaction_category(H, probe, INTERACTION_CAT_OPEN), "nothing answers the open key")
	TEST_ASSERT(!try_interaction_category(H, probe, INTERACTION_CAT_REPAIR), "nor a category with no intent")
	TEST_ASSERT_EQUAL(probe.opened, 0, "and nothing else ran")

/// A seat's button ops are its rider's abilities while buckled (a bike's engine), an exosuit's its pilot's while in the seat.
/datum/unit_test/menu_removal/rider_and_pilot_buttons

/datum/unit_test/menu_removal/rider_and_pilot_buttons/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/rider = allocate(/mob/living/carbon/human, T)
	var/obj/vehicle/bike/bike = allocate(/obj/vehicle/bike, T)
	TEST_ASSERT_NULL(op_entry(rider, "bike_toggle_engine", bike), "standing beside the bike gives no controls")
	TEST_ASSERT(bike.buckle_mob(rider, GLOB.authority_forced, FALSE), "the rider gets on")
	var/datum/action/op_ability/engine = op_entry(rider, "bike_toggle_engine", bike)
	TEST_ASSERT_NOTNULL(engine, "buckled on, the engine toggle is the rider's ability")
	TEST_ASSERT_EQUAL(engine?.ability_category, ABILITY_CATEGORY_VEHICLE, "in the Vehicle section")
	bike.unbuckle_mob(rider, TRUE)
	TEST_ASSERT_NULL(op_entry(rider, "bike_toggle_engine", bike), "off the bike, it goes")

	var/mob/living/carbon/human/pilot = allocate(/mob/living/carbon/human, T)
	var/obj/mecha/working/ripley/mech = allocate(/obj/mecha/working/ripley, T)
	TEST_ASSERT_NULL(op_entry(pilot, "mecha_connect", mech), "outside the exosuit there is no pilot button")
	TEST_ASSERT(move_into(mech, MECHA_SLOT_PILOT, pilot), "the pilot gets in")
	var/datum/action/op_ability/connect = op_entry(pilot, "mecha_connect", mech)
	TEST_ASSERT_NOTNULL(connect, "in the pilot seat, connecting to a port is the pilot's ability")
	TEST_ASSERT_EQUAL(connect?.ability_category, ABILITY_CATEGORY_VEHICLE, "in the Vehicle section")
	mech.go_out()
	TEST_ASSERT_NULL(op_entry(pilot, "mecha_connect", mech), "out of the seat, it goes")
