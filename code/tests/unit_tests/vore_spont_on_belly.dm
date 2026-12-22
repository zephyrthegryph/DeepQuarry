/// A belly's spontaneous-vore sides (the Spontaneous option of the belly editor): the sides whose belly it is, one belly per side, and
/// a renamed belly keeps its sides while a deleted one's go back to the selected belly.
/datum/unit_test/vore_spont_on_belly

/datum/unit_test/vore_spont_on_belly/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/datum/vore_look/panel = new(H)
	for(var/belly_name in list("Gullet", "Crop"))
		var/datum/op_result/made = op_ui_act(H, panel, "newbelly", list("val" = belly_name))
		TEST_ASSERT(made && (made.outcome & ACT_COMMITTED), "belly [belly_name] is made")
	op_ui_act(H, panel, "set_spont_belly", list("attribute" = "rear", "val" = "Gullet"))
	op_ui_act(H, panel, "set_spont_belly", list("attribute" = "front", "val" = "Gullet"))
	op_ui_act(H, panel, "set_spont_belly", list("attribute" = "left", "val" = "Crop"))
	TEST_ASSERT_EQUAL(json_encode(vore_spont_sides(H, "Gullet")), json_encode(list("rear", "front")), "the Gullet holds the sides set on it")
	TEST_ASSERT_EQUAL(json_encode(vore_spont_sides(H, "Crop")), json_encode(list("left")), "the Crop holds its own")

	// Turning a side on for another belly takes it from the one that had it.
	op_ui_act(H, panel, "set_spont_belly", list("attribute" = "front", "val" = "Crop"))
	TEST_ASSERT_EQUAL(json_encode(vore_spont_sides(H, "Gullet")), json_encode(list("rear")), "the front side left the Gullet")
	TEST_ASSERT_EQUAL(json_encode(vore_spont_sides(H, "Crop")), json_encode(list("front", "left")), "and is on the Crop")

	// The belly editor's data: the selected belly's option data names its sides (the Options sub-tab, 2).
	var/obj/belly/gullet = vore_spont_test_belly(H, "Gullet")
	set_vore_selected(H, gullet)
	op_ui_act(H, panel, "change_vore_tab", list("tab" = 2))
	var/list/selected = panel.get_selected_data(H)
	TEST_ASSERT_EQUAL(json_encode(selected?["belly_option_data"]?["spont_sides"]), json_encode(list("rear")), "the option data shows the selected belly's sides")

	// A rename keeps the sides on the belly.
	var/datum/op_result/renamed = op_ui_act(H, panel, "set_attribute", list("attribute" = "b_name", "val" = "Maw"))
	TEST_ASSERT(renamed && (renamed.outcome & ACT_COMMITTED), "the rename is accepted")
	TEST_ASSERT_EQUAL(gullet.name, "Maw", "the belly is renamed")
	TEST_ASSERT_EQUAL(vore_spont_name(H, "rear"), "Maw", "its side follows the new name")
	TEST_ASSERT_EQUAL(vore_spont_name(H, "left"), "Crop", "another belly's side is untouched")

	// A delete clears them: those sides go to the selected belly again.
	panel.vore_delete_belly_apply()
	TEST_ASSERT_NULL(vore_spont_test_belly(H, "Maw"), "the belly is gone")
	TEST_ASSERT_NULL(vore_spont_name(H, "rear"), "its side is cleared")
	TEST_ASSERT_EQUAL(json_encode(vore_spont_sides(H, "Crop")), json_encode(list("front", "left")), "the other belly keeps its sides")
	qdel(panel)

/proc/vore_spont_test_belly(mob/living/M, belly_name as text) as /obj/belly
	for(var/obj/belly/B as anything in M.vore_organs)
		if(B.name == belly_name)
			return B
	return null
