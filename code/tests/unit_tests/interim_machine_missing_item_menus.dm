/// Single-item menu rows without their item: a generic type match (req(/obj/item/x)) hides its row, in the hidden view (FAILS_HIDDEN, the
/// Nov 6 menu applicability rule); a state requirement still greys its row with the original refusal. Item click bindings do not change.
/datum/unit_test/hc_struct/cycler_missing_item_menu_parity
/datum/unit_test/hc_struct/cycler_missing_item_menu_parity/run_gate()
	var/mob/living/carbon/human/H = person()
	var/obj/machinery/suit_cycler/C = mach(/obj/machinery/suit_cycler, tile(3, 2))
	hidden_item_row(H, C, "cycler_insert_grab")
	hidden_item_row(H, C, "cycler_insert_helmet")
	hidden_item_row(H, C, "cycler_insert_suit")
	var/obj/item/clothing/head/helmet/space/void/helmet = allocate(/obj/item/clothing/head/helmet/space/void, tile(2, 2))
	TEST_ASSERT(H.put_in_active_hand(helmet), "the actor holds a real void helmet")
	var/list/row = item_menu_row(H, C, helmet, "cycler_insert_helmet")
	TEST_ASSERT(!row?["enabled"], "the original locked cycler still refuses a real helmet")
	TEST_ASSERT_EQUAL(row?["reason"], "the suit cycler is locked", "the real slot refusal follows the item requirement")
	TEST_ASSERT_NULL(C.helmet, "inspection never inserts the actual helmet")
	TEST_ASSERT_EQUAL(H.get_active_hand(), helmet, "inspection preserves the exact held helmet")

/datum/unit_test/hc_struct/recharger_missing_item_menu_parity
/datum/unit_test/hc_struct/recharger_missing_item_menu_parity/run_gate()
	var/mob/living/carbon/human/H = person()
	var/obj/machinery/recharge_station/C = mach(/obj/machinery/recharge_station, tile(3, 2))
	hidden_item_row(H, C, "recharge_station_part_replacement")
	hidden_item_row(H, C, "recharge_station_insert_grab")
	// The drag insert is reached only by dragging a mob onto the station: a menu pick has no dragged thing, so the Menu does not list it.
	for(var/list/row as anything in op_menu(H, C, null))
		TEST_ASSERT(row["key"] != "recharge_station_drag_insert", "the drag-only recharge_station_drag_insert op is not a menu line")
	var/obj/item/storage/part_replacer/R = allocate(/obj/item/storage/part_replacer, tile(2, 2))
	TEST_ASSERT(H.put_in_active_hand(R), "the actor holds a real rapid part exchange device")
	var/list/row = item_menu_row(H, C, R, "recharge_station_part_replacement")
	TEST_ASSERT(row?["enabled"], "the actual device passes the vacant station's original admission")
	TEST_ASSERT_NULL(C.slot_item(OCCUPANT_SLOT_RECHARGE_STATION), "inspection leaves the actual occupant bay empty")
	TEST_ASSERT_EQUAL(H.get_active_hand(), R, "inspection preserves the exact tool")

/datum/unit_test/hc_struct/proc/item_menu_row(mob/H, atom/C, obj/item/held, key as text) as /list
	var/list/found
	var/count = 0
	for(var/list/row as anything in op_menu(H, C, held))
		if(row["key"] == key)
			count++
			found = row
	TEST_ASSERT_EQUAL(count, 1, "the actual [key] op appears exactly once")
	return found

/datum/unit_test/hc_struct/proc/missing_item_row(mob/H, atom/C, key as text, reason as text) as null
	var/list/row = item_menu_row(H, C, null, key)
	TEST_ASSERT(!row?["enabled"], "the original [key] row is disabled with no held participant")
	TEST_ASSERT_EQUAL(row?["reason"], reason, "[key] retains the exact original missing-item refusal")

/// The row `key` is not offered to `H` with an empty hand and is in the Menu's hidden view: a generic type match with nothing held.
/datum/unit_test/hc_struct/proc/hidden_item_row(mob/H, atom/C, key as text) as null
	var/list/hidden = list()
	for(var/list/row as anything in op_menu(H, C, null, hidden))
		TEST_ASSERT(row["key"] != key, "an empty hand is not offered [key]")
	var/count = 0
	var/list/found
	for(var/list/row as anything in hidden)
		if(row["key"] == key)
			count++
			found = row
	TEST_ASSERT_EQUAL(count, 1, "[key] is in the hidden view once")
	TEST_ASSERT_EQUAL(found?["hidden_by"], "req", "[key] is hidden by its item type match (req), not by anything else")
