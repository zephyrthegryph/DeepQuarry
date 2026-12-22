// Wave (e) and (f) of the right-click menu removal: carried items' menu ops are their holder's abilities (menu(button =)), an item's main toggle
// and eject also answer Alt-click, a rename is a pen click, the hardsuit's and the PDA's controls are buttons of their windows, a vehicle's
// controls are its rider's abilities and an exosuit's its pilot's (only the features that exosuit has), and getting into an exosuit is a drag.

/datum/unit_test/menu_wave_items
	abstract_type = /datum/unit_test/menu_wave_items

/datum/unit_test/menu_wave_items/Run()
	test_driver_begin()
	run_gate()
	test_driver_end()

/datum/unit_test/menu_wave_items/proc/run_gate() as null
	return

/// A worn coat's buttons are an ability, and Alt-click does them; with an accessory pinned on, Alt-click takes the accessory off first.
/datum/unit_test/menu_wave_items/clothing_toggle

/datum/unit_test/menu_wave_items/clothing_toggle/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/clothing/suit/storage/toggle/labcoat/coat = allocate(/obj/item/clothing/suit/storage/toggle/labcoat, T)
	TEST_ASSERT(H.equip_to_slot_if_possible(coat, SLOT_ID_SUIT, quiet = TRUE), "the human puts the labcoat on")
	TEST_ASSERT_NOTNULL(op_entry(H, "toggle_toggle_verb", coat), "worn, the coat's buttons are an ability")
	var/was_open = coat.open
	var/datum/op_result/result = test_click(H, coat, null, GESTURE_ALT)
	TEST_ASSERT(result && findtext(result.key, "toggle_toggle_verb"), "Alt-click on the worn coat runs its toggle: [result?.key]")
	TEST_ASSERT_NOTEQUAL(coat.open, was_open, "and the coat is buttoned the other way")

	var/obj/item/clothing/under/color/grey/suit = allocate(/obj/item/clothing/under/color/grey, T)
	var/obj/item/clothing/accessory/armband/band = allocate(/obj/item/clothing/accessory/armband, T)
	TEST_ASSERT(H.equip_to_slot_if_possible(suit, SLOT_ID_UNIFORM, quiet = TRUE), "the human puts the jumpsuit on")
	suit.attach_accessory(null, band)
	TEST_ASSERT(band in suit.accessories, "the armband is on the jumpsuit")
	result = test_click(H, suit, null, GESTURE_ALT)
	TEST_ASSERT(result && findtext(result.key, "clothing_remove_accessory_alt"), "with an accessory on, Alt-click takes it off: [result?.key]")
	TEST_ASSERT(!(band in suit.accessories), "the armband came off")
	result = test_click(H, suit, null, GESTURE_ALT)
	TEST_ASSERT(result && findtext(result.key, "under_rollsuit_verb"), "with none, Alt-click is the jumpsuit's own toggle: [result?.key]")

/// A gun's mode: the harpoon's fire mode is its carrier's ability, and the toggle key changes it as Alt-click does.
/datum/unit_test/menu_wave_items/gun_mode

/datum/unit_test/menu_wave_items/gun_mode/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/bluespace_harpoon/harpoon = allocate(/obj/item/bluespace_harpoon, T)
	TEST_ASSERT(H.put_in_hands(harpoon), "the human holds the harpoon")
	var/datum/action/op_ability/entry = op_entry(H, "harpoon_verb_fire_mode", harpoon)
	TEST_ASSERT_NOTNULL(entry, "the fire mode is an ability while held")
	var/start = harpoon.mode
	TEST_ASSERT(entry.Trigger(), "the button changes the mode")
	TEST_ASSERT_NOTEQUAL(harpoon.mode, start, "the mode changed")
	TEST_ASSERT(try_interaction_category(H, harpoon, INTERACTION_CAT_TOGGLE), "the toggle key reaches it")
	TEST_ASSERT_EQUAL(harpoon.mode, start, "and changes it back")

/// A device setting: the mining scanner's sediment scan is a button while carried, and goes with the scanner.
/datum/unit_test/menu_wave_items/device_setting

/datum/unit_test/menu_wave_items/device_setting/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/mining_scanner/scanner = allocate(/obj/item/mining_scanner, T)
	TEST_ASSERT(H.put_in_hands(scanner), "the human holds the scanner")
	var/datum/action/op_ability/entry = op_entry(H, "toggle_sediment", scanner)
	TEST_ASSERT_NOTNULL(entry, "the sediment scan is an ability")
	var/start = scanner.sediment_scan
	TEST_ASSERT(entry.Trigger(), "the button runs")
	TEST_ASSERT_NOTEQUAL(scanner.sediment_scan, start, "and the setting changed")
	H.drop_from_inventory(scanner, T)
	TEST_ASSERT_NULL(op_entry(H, "toggle_sediment", scanner), "dropped, the button goes")

/// An item's eject on Alt-click: the tape comes out of a held tape recorder.
/datum/unit_test/menu_wave_items/item_eject_alt

/datum/unit_test/menu_wave_items/item_eject_alt/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/taperecorder/recorder = allocate(/obj/item/taperecorder, T)
	TEST_ASSERT(H.put_in_hands(recorder), "the human holds the recorder")
	var/obj/item/rectape/tape = recorder.mytape
	TEST_ASSERT_NOTNULL(tape, "it starts with a tape")
	var/datum/op_result/result = test_click(H, recorder, null, GESTURE_ALT)
	TEST_ASSERT(result && findtext(result.key, "eject"), "Alt-click on the recorder ejects: [result?.key]")
	TEST_ASSERT_NULL(recorder.mytape, "the tape is out")
	TEST_ASSERT_EQUAL(tape.loc, H, "into the human's hand")

/// A rename is a pen click: a pen on a data card asks for the label and names the card.
/datum/unit_test/menu_wave_items/pen_rename

/datum/unit_test/menu_wave_items/pen_rename/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/card/data/card = allocate(/obj/item/card/data, T)
	var/obj/item/pen/pen = allocate(/obj/item/pen, T)
	TEST_ASSERT(H.put_in_hands(card), "the human holds the card")
	H.swap_hand()
	TEST_ASSERT(H.put_in_hands(pen), "and the pen in the other hand")
	TEST_ASSERT_EQUAL(H.get_active_hand(), pen, "the pen is the active hand")
	var/datum/op_result/result = test_click(H, card, pen)
	TEST_ASSERT(result && findtext(result.key, "data_label_effect"), "the pen on the card is its label op: [result?.key]")
	test_answer(H, "fuel logs")
	TEST_ASSERT(findtext(card.name, "fuel logs"), "the card is labelled: [card.name]")
	TEST_ASSERT_NULL(op_entry(H, "data_label_effect", card), "and a rename is no ability button")

/// The hardsuit's window has a Deploy all button: every piece goes on the wearer.
/datum/unit_test/menu_wave_items/rig_window_button

/datum/unit_test/menu_wave_items/rig_window_button/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/rig/eva/rig = allocate(/obj/item/rig/eva, T)
	rig.set_security_check_enabled(FALSE)
	TEST_ASSERT(H.equip_to_slot_if_possible(rig, SLOT_ID_BACK, quiet = TRUE), "the human wears the hardsuit")
	rig.put_on_done(H) // the end of the put_on wait: the suit knows its wearer
	TEST_ASSERT_EQUAL(rig.wearer(), H, "the suit is the human's")
	TEST_ASSERT_NULL(op_entry(H, "deploy_suit", rig), "deploying is a window button, not an ability")
	var/datum/op_result/result = test_ui(H, rig, "deploy_suit", list())
	TEST_ASSERT(test_op_committed(result), "the window's Deploy all ran: [result?.outcome] [result?.reason]")
	TEST_ASSERT_EQUAL(H.get_equipped_item(SLOT_ID_HEAD), rig.helmet, "the helmet is on")
	TEST_ASSERT_EQUAL(H.get_equipped_item(SLOT_ID_SHOES), rig.boots, "and the boots")

/// The PDA's window takes its pen out (and resets it): the old menu entries are its buttons.
/datum/unit_test/menu_wave_items/pda_window_button

/datum/unit_test/menu_wave_items/pda_window_button/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/pda/pda = allocate(/obj/item/pda, T)
	TEST_ASSERT(H.put_in_hands(pda), "the human holds the PDA")
	H.swap_hand()
	var/obj/item/pen/pen = locate_within(pda, /obj/item/pen)
	TEST_ASSERT_NOTNULL(pen, "the PDA has its pen")
	TEST_ASSERT(pda.ui_data_obj_item_pda(H, null, null)["pen"], "its window shows the pen")
	var/datum/op_result/result = test_ui(H, pda, "RemovePen", list())
	TEST_ASSERT(test_op_committed(result), "the window's pen button ran")
	TEST_ASSERT_NULL(locate_within(pda, /obj/item/pen), "the pen is out of the PDA")
	TEST_ASSERT_EQUAL(pen.loc, H, "in the free hand")
	TEST_ASSERT(test_op_committed(test_ui(H, pda, "ResetPda", list())), "the window's reset button runs")

/// A cargo train engine's controls are its rider's abilities: starting the engine from the button.
/datum/unit_test/menu_wave_items/vehicle_rider_button

/datum/unit_test/menu_wave_items/vehicle_rider_button/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/vehicle/train/engine/engine = allocate(/obj/vehicle/train/engine, T)
	TEST_ASSERT_NULL(op_entry(H, "engine_start_engine", engine), "beside the engine there is no control")
	TEST_ASSERT(engine.buckle_mob(H, GLOB.authority_forced, FALSE), "the rider gets on")
	var/datum/action/op_ability/start = op_entry(H, "engine_start_engine", engine)
	TEST_ASSERT_NOTNULL(start, "riding, starting the engine is an ability")
	TEST_ASSERT_EQUAL(start?.ability_category, ABILITY_CATEGORY_VEHICLE, "in the Vehicle section")
	TEST_ASSERT_NOTNULL(op_entry(H, "engine_remove_key", engine), "so is taking the key out")
	TEST_ASSERT(start.Trigger(), "the button runs")
	TEST_ASSERT(engine.on, "and the engine is running")

/// An exosuit's pilot buttons: a Durand's pilot has its defence mode, a Ripley's has not (the feature is when(nameof(defence_mode_possible))).
/datum/unit_test/menu_wave_items/mech_pilot_button

/datum/unit_test/menu_wave_items/mech_pilot_button/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/pilot = allocate(/mob/living/carbon/human, T)
	var/obj/mecha/combat/durand/durand = allocate(/obj/mecha/combat/durand, T)
	TEST_ASSERT(move_into(durand, MECHA_SLOT_PILOT, pilot), "the pilot gets into the Durand")
	var/datum/action/op_ability/defence = op_entry(pilot, "mecha_defence", durand)
	TEST_ASSERT_NOTNULL(defence, "the Durand's defence mode is a pilot button")
	TEST_ASSERT_NOTNULL(op_entry(pilot, "mecha_lights", durand), "as are its lights")
	TEST_ASSERT_NULL(op_entry(pilot, "mecha_phasing", durand), "but not a phasing it does not have")
	for(var/datum/action/innate/mecha/legacy in pilot.actions)
		TEST_ASSERT(istype(legacy, /datum/action/innate/mecha/mech_cycle_equip), "the only innate mech action left is the equipment cycle: [legacy.type]")
	TEST_ASSERT(defence.Trigger(), "the button runs")
	TEST_ASSERT(durand.defence_mode, "and defence mode is on")
	durand.go_out()

	var/mob/living/carbon/human/other = allocate(/mob/living/carbon/human, T)
	var/obj/mecha/working/ripley/ripley = allocate(/obj/mecha/working/ripley, T)
	TEST_ASSERT(move_into(ripley, MECHA_SLOT_PILOT, other), "a pilot gets into the Ripley")
	TEST_ASSERT_NULL(op_entry(other, "mecha_defence", ripley), "a Ripley has no defence mode button")
	TEST_ASSERT_NOTNULL(op_entry(other, "ripley_detect_ore", ripley), "it has its ore detector")
	ripley.go_out()

/// Getting into an exosuit is a drag of yourself onto it: it starts the climb in.
/datum/unit_test/menu_wave_items/mech_drag_enter

/datum/unit_test/menu_wave_items/mech_drag_enter/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/mecha/working/ripley/ripley = allocate(/obj/mecha/working/ripley, T)
	var/datum/input_event/drag/drop = new(H, H, ripley, list(T, T, "mapwindow.map", "mapwindow.map", "left=1"), TRUE)
	var/datum/op_result/result = input_resolve_drag(drop)
	TEST_ASSERT(result && findtext(result.key, "mecha_drag"), "dragging yourself onto the exosuit is its enter op: [result?.key]")
	TEST_ASSERT_EQUAL(test_actor_busy(H), 1, "and the climb in has started")

/datum/unit_test/menu_wave_items/mech_inspect_enter/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/mecha/working/ripley/ripley = allocate(/obj/mecha/working/ripley, T)
	test_menu(H, ripley, "mecha_enter")
	TEST_ASSERT_EQUAL(test_actor_busy(H), 1, "Inspect starts the same pilot climb as a self-drag")
