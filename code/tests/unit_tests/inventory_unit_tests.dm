// Mob inventory on ledger slots (roadmap C3, doc/rewrite/containment.md §6):
// equip, unequip, pickup and drop across slots for humans, simple mobs and
// cyborgs; throwing; restraints; pockets and suit storage through their
// constraints; and a conservation fuzz with a mob as the holder.

/// Checks that `I` is in `M`'s slot `id` and nowhere else, per the ledger.
/datum/unit_test/proc/assert_in_slot(mob/M, obj/item/I, id as text, label as text) as null
	TEST_ASSERT_EQUAL(M.get_equipped_item(id), I, "[label]: [I] should be in [id]")
	TEST_ASSERT_EQUAL(I.loc, M, "[label]: [I] should be inside [M]")
	TEST_ASSERT_EQUAL(M.inventory_slot_id(I), id, "[label]: the ledger should list [I] in [id]")
	verify_ledger(M, label)

// ---- Humans ----

/datum/unit_test/inventory_human_equip_parity

/datum/unit_test/inventory_human_equip_parity/Run()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	// Slot, item type, in wearing order (the ID and pockets need the jumpsuit).
	var/list/cases = list(
		list(SLOT_ID_UNIFORM, SLOT_ID_UNIFORM, /obj/item/clothing/under/color/grey),
		list(SLOT_ID_SUIT, SLOT_ID_SUIT, /obj/item/clothing/suit/storage/hazardvest),
		list(SLOT_ID_BACK, SLOT_ID_BACK, /obj/item/storage/backpack),
		list(SLOT_ID_BELT, SLOT_ID_BELT, /obj/item/storage/belt/utility),
		list(SLOT_ID_HEAD, SLOT_ID_HEAD, /obj/item/clothing/head/hardhat),
		list(SLOT_ID_MASK, SLOT_ID_MASK, /obj/item/clothing/mask/breath),
		list(SLOT_ID_GLOVES, SLOT_ID_GLOVES, /obj/item/clothing/gloves/black),
		list(SLOT_ID_SHOES, SLOT_ID_SHOES, /obj/item/clothing/shoes/black),
		list(SLOT_ID_EYES, SLOT_ID_EYES, /obj/item/clothing/glasses/meson),
		list(SLOT_ID_EAR_L, SLOT_ID_EAR_L, /obj/item/radio/headset),
		list(SLOT_ID_ID, SLOT_ID_ID, /obj/item/card/id),
		list(SLOT_ID_POCKET_L, SLOT_ID_POCKET_L, /obj/item/pen),
		list(SLOT_ID_POCKET_R, SLOT_ID_POCKET_R, /obj/item/pen),
	)
	var/list/worn = list()
	for(var/list/c as anything in cases)
		var/slot = c[1]
		var/id = c[2]
		var/path = c[3]
		var/obj/item/I = allocate(path, T)
		var/why = I.equip_refusal(H, slot)
		TEST_ASSERT_NULL(why, "[path] into [id] was refused: [why]")
		TEST_ASSERT(H.equip_to_slot_if_possible(I, slot, quiet = TRUE), "[path] should equip into [id]")
		assert_in_slot(H, I, id, "equip [id]")
		TEST_ASSERT_EQUAL(H.inventory_slot_id(I), id, "inventory_slot_id for [id]")
		worn[id] = I

	// Occupied slots refuse, and a refused move changes nothing.
	var/obj/item/clothing/head/hardhat/spare = allocate(/obj/item/clothing/head/hardhat, T)
	TEST_ASSERT(findtext(spare.equip_refusal(H, SLOT_ID_HEAD), "already wearing"), "a second hat should be refused")
	TEST_ASSERT(!H.equip_to_slot_if_possible(spare, SLOT_ID_HEAD, quiet = TRUE), "a second hat should not equip")
	TEST_ASSERT_EQUAL(spare.loc, T, "a refused hat stays where it was")
	var/obj/item/tool/wrench/W = allocate(/obj/item/tool/wrench, T)
	TEST_ASSERT(W.equip_refusal(H, SLOT_ID_SHOES), "a wrench isn't shoes")

	// get_equipped_items(): worn and held, not pockets.
	var/list/items = H.get_equipped_items()
	TEST_ASSERT(worn[SLOT_ID_HEAD] in items, "get_equipped_items lists the hat")
	TEST_ASSERT(!(worn[SLOT_ID_POCKET_L] in items), "get_equipped_items leaves pockets out, as before")

	// Unequip each; taking the jumpsuit off drops the ID and pockets.
	var/obj/item/uniform = worn[SLOT_ID_UNIFORM]
	var/obj/item/vest = worn[SLOT_ID_SUIT]
	TEST_ASSERT(!H.unEquip(uniform), "the hazard vest covers the jumpsuit")
	assert_in_slot(H, uniform, SLOT_ID_UNIFORM, "a covered uniform stays equipped")
	TEST_ASSERT(H.unEquip(vest), "the covering vest comes off first")
	TEST_ASSERT_EQUAL(vest.loc, T, "the vest lands on the floor")
	TEST_ASSERT_NULL(H.get_equipped_item(SLOT_ID_SUIT), "the suit slot is now empty")
	TEST_ASSERT(H.unEquip(uniform), "the uncovered jumpsuit comes off")
	TEST_ASSERT_EQUAL(uniform.loc, T, "the jumpsuit lands on the floor")
	for(var/id in list(SLOT_ID_ID, SLOT_ID_POCKET_L, SLOT_ID_POCKET_R))
		var/obj/item/I = worn[id]
		TEST_ASSERT_NULL(H.get_equipped_item(id), "[id] empties with the jumpsuit")
		TEST_ASSERT_EQUAL(I.loc, T, "[id]'s item falls to the floor")
	for(var/id in list(SLOT_ID_BACK, SLOT_ID_BELT, SLOT_ID_HEAD, SLOT_ID_MASK, SLOT_ID_GLOVES, SLOT_ID_SHOES, SLOT_ID_EYES, SLOT_ID_EAR_L))
		var/obj/item/I = worn[id]
		H.drop_from_inventory(I)
		TEST_ASSERT_NULL(H.get_equipped_item(id), "[id] is empty after dropping")
		TEST_ASSERT_EQUAL(I.loc, T, "[id]'s item is on the floor")
		TEST_ASSERT(!(I in H.get_worn_clothing()), "[id]'s item left get_worn_clothing()")
	TEST_ASSERT(!length(H.get_worn_clothing()), "nothing is worn at the end")
	verify_ledger(H, "after unequipping")

/datum/unit_test/inventory_human_pickup_drop

/datum/unit_test/inventory_human_pickup_drop/Run()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/tool/wrench/A = allocate(/obj/item/tool/wrench, T)
	var/obj/item/tool/screwdriver/B = allocate(/obj/item/tool/screwdriver, T)
	var/obj/item/tool/crowbar/C = allocate(/obj/item/tool/crowbar, T)
	H.set_hand(FALSE) // right hand active

	TEST_ASSERT(H.put_in_hands(A), "the first item goes in a hand")
	assert_in_slot(H, A, SLOT_ID_HAND_R, "pickup to the active hand")
	TEST_ASSERT_EQUAL(H.get_active_hand(), A, "get_active_hand reads the right hand")
	TEST_ASSERT(H.put_in_hands(B), "the second item goes in the other hand")
	assert_in_slot(H, B, SLOT_ID_HAND_L, "pickup to the inactive hand")
	TEST_ASSERT_EQUAL(H.get_inactive_hand(), B, "get_inactive_hand reads the left hand")
	TEST_ASSERT(!H.put_in_hands(C), "a third item has no hand")
	TEST_ASSERT_EQUAL(C.loc, T, "an item with no free hand lands on the floor")

	// Hand to hand is a move within the mob.
	H.drop_from_inventory(B)
	TEST_ASSERT(H.put_in_l_hand(A), "an item moves from one hand to the other")
	assert_in_slot(H, A, SLOT_ID_HAND_L, "hand to hand")
	TEST_ASSERT_NULL(H.get_right_hand(), "the right hand is empty after the move")

	// Hand to a worn slot and back.
	var/obj/item/storage/belt/utility/belt = allocate(/obj/item/storage/belt/utility, T)
	TEST_ASSERT(H.put_in_r_hand(belt), "pick up the belt")
	TEST_ASSERT(H.equip_to_slot_if_possible(belt, SLOT_ID_BELT, quiet = TRUE), "belt from hand to waist")
	assert_in_slot(H, belt, SLOT_ID_BELT, "hand to belt")
	TEST_ASSERT_NULL(H.get_right_hand(), "the hand is empty once the belt is worn")
	TEST_ASSERT(H.put_in_r_hand(belt), "belt from waist to hand")
	assert_in_slot(H, belt, SLOT_ID_HAND_R, "belt to hand")
	TEST_ASSERT_NULL(H.get_equipped_item(SLOT_ID_BELT), "the belt slot is empty")

	// Drop the active hand.
	H.set_hand(FALSE)
	H.drop_item()
	TEST_ASSERT_EQUAL(belt.loc, T, "drop_item puts the active hand's item on the floor")
	TEST_ASSERT_NULL(H.get_right_hand(), "the dropped hand is empty")

	// temporarilyRemoveItemFromInventory: still inside, in no equip slot.
	TEST_ASSERT(H.temporarilyRemoveItemFromInventory(A), "temporary removal works")
	TEST_ASSERT_EQUAL(A.loc, H, "a temporarily removed item stays inside")
	TEST_ASSERT_NULL(H.inventory_slot_id(A), "a temporarily removed item is in no equip slot")
	TEST_ASSERT_NULL(H.get_left_hand(), "and its hand is empty")
	verify_ledger(H, "after temporary removal")

/// Throwing: the item leaves the hand through the drop path, then flies.
/datum/unit_test/inventory_throw

/datum/unit_test/inventory_throw/Run()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/turf/target = get_step(T, EAST)
	if(!target || target.density)
		target = get_step(T, WEST)
	var/obj/item/tool/wrench/W = allocate(/obj/item/tool/wrench, T)
	H.set_hand(FALSE)
	TEST_ASSERT(H.put_in_r_hand(W), "hold the wrench")
	TEST_ASSERT(H.throw_item(target), "throw it")
	TEST_ASSERT_NULL(H.get_right_hand(), "the thrown item left the hand")
	TEST_ASSERT_NOTEQUAL(W.loc, H, "the thrown item left the mob")
	TEST_ASSERT_NULL(H.inventory_slot_id(W), "the ledger no longer lists it")
	verify_ledger(H, "after throwing")

/// Restraints: handcuffs and legcuffs are slots; cuffing drops what the hands hold.
/datum/unit_test/inventory_cuffs

/datum/unit_test/inventory_cuffs/Run()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/tool/wrench/W = allocate(/obj/item/tool/wrench, T)
	H.put_in_hands(W)
	var/obj/item/handcuffs/cuffs = allocate(/obj/item/handcuffs, T)
	TEST_ASSERT(H.equip_to_slot(cuffs, SLOT_ID_HANDCUFFED), "cuffs go on")
	assert_in_slot(H, cuffs, SLOT_ID_HANDCUFFED, "handcuffed")
	TEST_ASSERT(H.restrained(), "a cuffed mob is restrained")
	TEST_ASSERT_EQUAL(W.loc, T, "cuffing drops what the hands hold")
	var/obj/item/tool/wrench/W2 = allocate(/obj/item/tool/wrench, T)
	TEST_ASSERT(W2.equip_refusal(H, SLOT_ID_HANDCUFFED), "only handcuffs go on the wrists")
	var/obj/item/handcuffs/second = allocate(/obj/item/handcuffs, T)
	TEST_ASSERT(!H.equip_to_slot(second, SLOT_ID_HANDCUFFED), "the wrists take one pair")
	H.drop_from_inventory(cuffs)
	TEST_ASSERT(!H.restrained(), "uncuffed")
	TEST_ASSERT_NULL(H.get_equipped_item(SLOT_ID_HANDCUFFED), "the cuff slot is empty")

	var/obj/item/handcuffs/legcuffs/leg = allocate(/obj/item/handcuffs/legcuffs, T)
	TEST_ASSERT(H.equip_to_slot(leg, SLOT_ID_LEGCUFFED), "legcuffs go on")
	assert_in_slot(H, leg, SLOT_ID_LEGCUFFED, "legcuffed")
	TEST_ASSERT(!H.equip_to_slot(allocate(/obj/item/handcuffs, T), SLOT_ID_LEGCUFFED), "handcuffs don't go on the ankles")
	H.drop_from_inventory(leg)
	TEST_ASSERT_NULL(H.get_equipped_item(SLOT_ID_LEGCUFFED), "the legcuff slot is empty")
	verify_ledger(H, "after cuffs")

/// Pockets and suit storage are slots whose acceptance is the P3 constraints.
/datum/unit_test/inventory_pockets_suit_storage

/datum/unit_test/inventory_pockets_suit_storage/Run()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/pen/pen = allocate(/obj/item/pen, T)
	var/obj/item/storage/toolbox/toolbox = allocate(/obj/item/storage/toolbox, T)
	TEST_ASSERT_EQUAL(pen.equip_refusal(H, SLOT_ID_POCKET_L), "you need a jumpsuit first", "a pocket needs a jumpsuit")
	TEST_ASSERT(!move_into(H, SLOT_ID_POCKET_L, pen, H), "the ledger slot refuses it too")
	TEST_ASSERT_EQUAL(pen.loc, T, "a refused pen stays put")
	var/obj/item/clothing/under/color/grey/U = allocate(/obj/item/clothing/under/color/grey, T)
	TEST_ASSERT(H.equip_to_slot_if_possible(U, SLOT_ID_UNIFORM, quiet = TRUE), "jumpsuit on")
	TEST_ASSERT_EQUAL(toolbox.equip_refusal(H, SLOT_ID_POCKET_L), "too big for a pocket", "a toolbox is too big")
	TEST_ASSERT(H.equip_to_slot_if_possible(pen, SLOT_ID_POCKET_L, quiet = TRUE), "pen into the pocket")
	assert_in_slot(H, pen, SLOT_ID_POCKET_L, "pocket")

	var/obj/item/storage/belt/utility/chief/full/tools = allocate(/obj/item/storage/belt/utility/chief/full, T)
	TEST_ASSERT(findtext(tools.equip_message(H, SLOT_ID_SUIT_STORAGE, tools.equip_refusal(H, SLOT_ID_SUIT_STORAGE)), "Try the belt slot"), "an empty waist is distinct from suit storage")
	for(var/id in equipment_wear_tags())
		if(item_fits_slot_flags(tools, id))
			continue
		var/refused = tools.equip_refusal(H, id)
		TEST_ASSERT(refused && findtext(tools.equip_message(H, id, refused), "wrong slot"), "incompatible wearable target [id] identifies the wrong slot")
	var/obj/item/pda/captain/pda = allocate(/obj/item/pda/captain, T)
	TEST_ASSERT(H.equip_to_slot_if_possible(pda, SLOT_ID_BELT, quiet = TRUE), "a PDA can occupy the waist")
	TEST_ASSERT(findtext(tools.equip_message(H, SLOT_ID_SUIT_STORAGE, tools.equip_refusal(H, SLOT_ID_SUIT_STORAGE)), "out of the belt slot"), "a PDA in the way gets actionable feedback")
	H.drop_from_inventory(pda)
	TEST_ASSERT(H.equip_to_slot_if_possible(tools, SLOT_ID_BELT, quiet = TRUE), "the CE belt needs no outer suit")
	assert_in_slot(H, tools, SLOT_ID_BELT, "CE belt at the waist")
	H.drop_from_inventory(tools)
	var/obj/item/pen/other = allocate(/obj/item/pen, T)
	TEST_ASSERT_EQUAL(other.equip_refusal(H, SLOT_ID_SUIT_STORAGE), "you need a suit first", "suit storage needs a suit")
	var/obj/item/clothing/suit/storage/hazardvest/vest = allocate(/obj/item/clothing/suit/storage/hazardvest, T)
	TEST_ASSERT(H.equip_to_slot_if_possible(vest, SLOT_ID_SUIT, quiet = TRUE), "vest on")
	TEST_ASSERT(H.equip_to_slot_if_possible(other, SLOT_ID_SUIT_STORAGE, quiet = TRUE), "a pen fits any suit storage")
	assert_in_slot(H, other, SLOT_ID_SUIT_STORAGE, "suit storage")

	// Taking the suit off drops suit storage; the jumpsuit drops the pockets.
	H.drop_from_inventory(vest)
	TEST_ASSERT_EQUAL(other.loc, T, "suit storage falls with the suit")
	H.drop_from_inventory(U)
	TEST_ASSERT_EQUAL(pen.loc, T, "pockets fall with the jumpsuit")
	verify_ledger(H, "after pockets")

// ---- Simple mobs ----

/datum/unit_test/inventory_simple_mob_hands

/datum/unit_test/inventory_simple_mob_hands/Run()
	var/turf/T = test_floor()
	var/mob/living/simple_mob/M = allocate(/mob/living/simple_mob/animal/passive/mouse, T)
	var/obj/item/tool/wrench/W = allocate(/obj/item/tool/wrench, T)
	M.set_has_hands(FALSE)
	TEST_ASSERT(!M.put_in_l_hand(W), "a mob without hands can't hold anything")
	TEST_ASSERT_EQUAL(W.loc, T, "the refused item stays on the floor")
	M.set_has_hands(TRUE)
	TEST_ASSERT(M.put_in_l_hand(W), "a handed simple mob holds it")
	assert_in_slot(M, W, SLOT_ID_HAND_L, "simple mob pickup")
	TEST_ASSERT(W.equip_refusal(M, SLOT_ID_HEAD), "a simple mob has no head slot")
	M.drop_l_hand()
	TEST_ASSERT_EQUAL(W.loc, T, "a simple mob drops to the floor")
	TEST_ASSERT_NULL(M.get_left_hand(), "its hand is empty")
	verify_ledger(M, "simple mob")

// ---- Cyborgs ----

/datum/unit_test/inventory_robot_modules

/datum/unit_test/inventory_robot_modules/Run()
	var/mob/living/silicon/robot/R = allocate(/mob/living/silicon/robot, test_floor())
	if(!R.module)
		rel_set(R, nameof(R.module), new /obj/item/robot_module/robot/standard(R))
	var/obj/item/tool = null
	for(var/obj/item/I in R.module.modules)
		TEST_ASSERT(!I.canremove, "module setup marks every constructed module tool nonremovable")
		if(!tool)
			tool = I
	TEST_ASSERT_NOTNULL(tool, "the standard module has tools")
	R.activate_module(tool)
	var/slot = R.module_slot_of(tool)
	TEST_ASSERT(slot, "an activated tool is in a module slot")
	assert_in_slot(R, tool, SLOT_ID_MODULE(slot), "module activation")
	R.select_module(slot)
	TEST_ASSERT_EQUAL(R.module_active, tool, "the slot is selected")
	TEST_ASSERT(tool in R.get_all_held_items(), "active modules count as held")
	R.uneq_active()
	TEST_ASSERT_EQUAL(tool.loc, R.module, "deactivating returns the tool to the module")
	TEST_ASSERT_NULL(R.module_active, "nothing is selected")
	TEST_ASSERT_NULL(R.get_module_slot(slot), "the slot is empty")

	// A move that bypasses the robot's procs still clears the selection.
	R.activate_module(tool)
	slot = R.module_slot_of(tool)
	R.select_module(slot)
	tool.forceMove(R.module)
	TEST_ASSERT_NULL(R.module_active, "the slot signal clears the selection")
	TEST_ASSERT_NULL(R.get_module_slot(slot), "and the slot")
	verify_ledger(R, "robot")

// ---- Conservation fuzz ----

/// C1's conservation checks, with a human as the holder: random pickups,
/// equips, unequips, transfers and raw moves; after every step the ledger
/// matches the mob's contents, every item is listed once, and each equip slot
/// holds at most one item.
/datum/unit_test/inventory_conservation_fuzz

/datum/unit_test/inventory_conservation_fuzz/Run()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/list/paths = list(
		/obj/item/clothing/under/color/grey,
		/obj/item/clothing/suit/storage/hazardvest,
		/obj/item/clothing/head/hardhat,
		/obj/item/clothing/gloves/black,
		/obj/item/clothing/shoes/black,
		/obj/item/clothing/mask/breath,
		/obj/item/storage/backpack,
		/obj/item/pen,
		/obj/item/pen,
		/obj/item/tool/wrench,
		/obj/item/tool/screwdriver,
		/obj/item/handcuffs,
	)
	var/list/things = list()
	for(var/path in paths)
		things += allocate(path, T)
	var/list/equip_slots = list(SLOT_ID_HAND_L, SLOT_ID_HAND_R, SLOT_ID_BACK, SLOT_ID_SUIT, SLOT_ID_UNIFORM, SLOT_ID_HEAD, SLOT_ID_GLOVES, SLOT_ID_SHOES, SLOT_ID_MASK, SLOT_ID_POCKET_L, SLOT_ID_POCKET_R, SLOT_ID_SUIT_STORAGE, SLOT_ID_HANDCUFFED)
	var/moved = 0
	var/refused = 0
	for(var/step in 1 to 300)
		var/obj/item/I = pick(things)
		var/op = pick(30; "equip", 20; "pickup", 15; "drop", 10; "remove_raw", 10; "insert_raw", 10; "temporary", 5; "swap")
		var/atom/before = I.loc
		switch(op)
			if("equip")
				var/slot = pick(equip_slots)
				if(H.equip_to_slot_if_possible(I, slot, quiet = TRUE))
					moved++
					if(H.get_equipped_item(slot) != I)
						TEST_FAIL("step [step]: equip reported success but [I] isn't in slot [slot]")
						return
				else
					refused++
			if("pickup")
				if(I.loc != H && H.put_in_hands(I))
					moved++
			if("drop")
				if(I.loc == H)
					H.drop_from_inventory(I)
					if(I.loc == H)
						TEST_FAIL("step [step]: dropped [I] is still inside")
						return
					moved++
			if("remove_raw")
				if(I.loc == H)
					I.forceMove(T)
			if("insert_raw")
				if(I.loc != H)
					I.forceMove(H)
			if("temporary")
				if(H.temporarilyRemoveItemFromInventory(I, TRUE))
					moved++
			if("swap")
				H.swap_hand()
		if(QDELETED(H))
			TEST_FAIL("step [step]: the mob was deleted")
			return
		if(!inventory_fuzz_check(H, things, "step [step] ([op] [I] from [before])"))
			return
	TEST_NOTICE(src, "moves [moved], refused [refused]")
	TEST_ASSERT(moved >= 30, "the fuzz exercised real moves ([moved])")
	TEST_ASSERT(refused >= 5, "the fuzz exercised refusals ([refused])")

/datum/unit_test/inventory_conservation_fuzz/proc/inventory_fuzz_check(mob/living/carbon/human/H, list/things, label as text) as num
	if(!verify_ledger(H, label))
		return FALSE
	var/datum/ledger/L = ledger_probe(H)
	for(var/obj/item/I as anything in things)
		if(QDELETED(I))
			continue
		if(!I.loc)
			TEST_FAIL("[label]: [I] was lost to nullspace")
			return FALSE
		var/listed = L.entries[slot_known(I)] ? 1 : 0
		if(listed != (I.loc == H ? 1 : 0))
			TEST_FAIL("[label]: [I] in [I.loc] is listed [listed] times by the mob's ledger")
			return FALSE
		var/id = H.inventory_slot_id(I)
		if(id && H.get_equipped_item(id) != I)
			TEST_FAIL("[label]: [I] is in [id] but the slot reads [H.get_equipped_item(id)]")
			return FALSE
	for(var/datum/relation_definition/slot/def as anything in L.defs)
		if(def.capacity_model == SLOT_CAPACITY_COUNT && length(L.slots[def.slot_id]) > def.capacity)
			TEST_FAIL("[label]: [def.slot_id] holds [length(L.slots[def.slot_id])] things")
			return FALSE
	return TRUE

/// Configuration must be complete when the real constructor returns, including subtype tools.
/datum/unit_test/inventory_power_tool_setup

/datum/unit_test/inventory_power_tool_setup/Run()
	var/obj/item/mecha_parts/mecha_equipment/tool/powertool/P = allocate(/obj/item/mecha_parts/mecha_equipment/tool/powertool, test_floor())
	TEST_ASSERT_NOTNULL(P.my_tool, "the declared power tool child exists")
	TEST_ASSERT_EQUAL(P.my_tool.name, P.name, "power tool setup names its child after the equipment")
	TEST_ASSERT(P.my_tool.anchored, "power tool setup anchors its child")
	TEST_ASSERT(!P.my_tool.canremove, "power tool setup marks its child nonremovable")
	TEST_ASSERT_EQUAL(P.my_tool.loc, P, "setup preserves child custody")
	var/obj/item/mecha_parts/mecha_equipment/tool/powertool/inflatables/D = allocate(/obj/item/mecha_parts/mecha_equipment/tool/powertool/inflatables, test_floor())
	TEST_ASSERT_EQUAL(D.my_deployer, D.my_tool, "subtype initializer still borrows the same configured child")
	TEST_ASSERT_EQUAL(D.my_tool.name, D.name, "inherited setup configures the subtype child")
	TEST_ASSERT(D.my_tool.anchored && !D.my_tool.canremove, "inherited setup applies both subtype child flags")

/datum/unit_test/inventory_multiple_augment_setup

/datum/unit_test/inventory_multiple_augment_setup/Run()
	var/obj/item/organ/internal/augment/armmounted/shoulder/multiple/M = allocate(/obj/item/organ/internal/augment/armmounted/shoulder/multiple, test_floor())
	TEST_ASSERT_NOTNULL(M.my_radial_icon, "ancestor setup creates the augment radial image")
	var/list/tools = M.all_integrated_tools()
	TEST_ASSERT(length(tools) > 0, "real declared starting tools exist")
	TEST_ASSERT(length(M.synths) > 0, "real declared starting synthesizers exist")
	TEST_ASSERT_EQUAL(length(M.integrated_tool_images), length(tools), "every configured tool has a radial image")
	var/stacks = 0
	for(var/obj/item/I as anything in tools)
		TEST_ASSERT(!I.canremove, "every augment tool is nonremovable")
		TEST_ASSERT_EQUAL(tooling_of(I).speed, tooling_of(M).speed, "every augment tool inherits configured toolspeed")
		TEST_ASSERT_EQUAL(item_my_augment(I), M, "each tool points back to its owning augment")
		TEST_ASSERT_EQUAL(I.loc, M, "each stowed tool remains in the augment")
		TEST_ASSERT(findtext(I.name, "integrated ") == 1, "setup labels every carried tool")
		TEST_ASSERT_NOTNULL(M.integrated_tool_images[I.name], "configured names index the radial images")
		if(istype(I, /obj/item/stack))
			var/obj/item/stack/S = I
			stacks++
			TEST_ASSERT_EQUAL(S.uses_charge, length(M.synths), "stack tools use every configured synthesizer")
			for(var/datum/matter_synth/MS as anything in M.synths)
				TEST_ASSERT(MS in S.synths, "stack tools borrow actual augment synthesizers")
	TEST_ASSERT(stacks > 0, "the real multi-tool augment exercises stack synthesizer setup")

/// Swapping and selecting hands only ever lands on a hand that exists and works; losing a hand moves the selection to one that works,
/// and with no working hand nothing is selected.
/datum/unit_test/active_hand_only_working_hands

/datum/unit_test/active_hand_only_working_hands/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	H.set_hand(FALSE)
	H.settle_active_hand()
	TEST_ASSERT(!isnull(H.hand) && !H.hand, "a whole body starts on the right hand")
	H.swap_hand()
	TEST_ASSERT(H.hand, "swap reaches the working left hand")

	var/obj/item/organ/external/left = H.organs_by_name[BP_L_HAND]
	TEST_ASSERT(left, "the test body has a left hand")
	left.droplimb(TRUE)
	TEST_ASSERT(!isnull(H.hand) && !H.hand, "losing the active left hand moves the selection to the right")
	H.swap_hand()
	TEST_ASSERT(!isnull(H.hand) && !H.hand, "swap cannot select the missing left hand")
	H.activate_hand("left")
	TEST_ASSERT(!isnull(H.hand) && !H.hand, "select cannot pick the missing left hand")

	var/obj/item/organ/external/right = H.organs_by_name[BP_R_HAND]
	TEST_ASSERT(right, "the test body has a right hand")
	right.droplimb(TRUE)
	TEST_ASSERT_NULL(H.hand, "with no working hand nothing is selected")
	H.swap_hand()
	TEST_ASSERT_NULL(H.hand, "swap with no working hand selects nothing")
	qdel(left) // the dropped hands lie on the test floor
	qdel(right)

/// A body whose selected hand was never there is moved off it when a player takes it (spawn).
/datum/unit_test/active_hand_settles_on_spawn

/datum/unit_test/active_hand_settles_on_spawn/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/organ/external/left = H.organs_by_name[BP_L_HAND]
	left.droplimb(TRUE)
	H.set_hand(TRUE) // as a save or an old body could leave it
	H.settle_active_hand() // what Login() runs
	TEST_ASSERT(!isnull(H.hand) && !H.hand, "a body with no left hand settles on the right")
	qdel(left) // the dropped hand lies on the test floor
