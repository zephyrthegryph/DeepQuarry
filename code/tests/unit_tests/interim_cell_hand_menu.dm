/// The cell's self-use pair (electrovore_charge under stance(I_HELP), electrovore_drain under stance(I_HURT)) is one Menu choice: the Menu
/// lists the variant for the actor's stance and leaves the other out (op_menu_stance_skips(), since c8e5ea99186). The listed row's
/// active/inactive hand admission is exact, and fresh on every menu read.
/datum/unit_test/hc_struct/cell_hand_menu_admission
/datum/unit_test/hc_struct/cell_hand_menu_admission/run_gate()
	var/mob/living/carbon/human/H = person()
	var/obj/item/cell/C = allocate(/obj/item/cell, tile(3, 2))
	for(var/mode in list("off", "on"))
		H.combat_mode_key(mode)
		check_cell_hand_rows(H, C, FALSE)
		TEST_ASSERT(H.put_in_active_hand(C), "the actual actor takes the cell in its active hand")
		TEST_ASSERT_EQUAL(H.get_active_hand(), C, "the real active hand is the exact cell")
		check_cell_hand_rows(H, C, TRUE)
		TEST_ASSERT(H.drop_from_inventory(C), "the actual actor releases the active cell")
		check_cell_hand_rows(H, C, FALSE)
		TEST_ASSERT(H.put_in_inactive_hand(C), "the actual actor takes the cell in its inactive hand")
		TEST_ASSERT_EQUAL(H.get_inactive_hand(), C, "the real inactive hand is the exact cell")
		check_cell_hand_rows(H, C, TRUE)
		TEST_ASSERT(H.drop_from_inventory(C), "the actual actor releases the inactive cell")
		check_cell_hand_rows(H, C, FALSE)
	H.combat_mode_key("off")

/// The Menu lists the stance's variant (charge on help, drain on harm) and not the other, enabled exactly when `expected`.
/datum/unit_test/hc_struct/cell_hand_menu_admission/proc/check_cell_hand_rows(mob/living/carbon/human/H, obj/item/cell/C, expected as num) as null
	var/list/rows = op_menu(H, C, H.get_active_hand())
	var/shown = H.input_stance() == I_HURT ? "electrovore_drain" : "electrovore_charge"
	var/hidden = shown == "electrovore_drain" ? "electrovore_charge" : "electrovore_drain"
	var/list/found
	for(var/list/row as anything in rows)
		TEST_ASSERT(row["key"] != hidden, "[hidden] is the other stance's variant of the one choice, so the Menu leaves it out")
		if(row["key"] == shown)
			found = row
	TEST_ASSERT_NOTNULL(found, "the [shown] row stays listed whatever the hands hold")
	TEST_ASSERT_EQUAL(!!found?["enabled"], expected, "[shown] admission follows the exact current hand state")
	if(!expected)
		TEST_ASSERT_EQUAL(found?["reason"], "not in your hand", "[shown] keeps the original refusal")
