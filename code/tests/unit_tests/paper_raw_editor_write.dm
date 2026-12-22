/// The window's raw editor action stores what the write prompt stores for the same text.
/datum/unit_test/paper_raw_editor_matches_prompt/Run()
	test_driver_begin()
	exercise_write()
	test_driver_end()

/datum/unit_test/paper_raw_editor_matches_prompt/proc/exercise_write() as null
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/actor = allocate(/mob/living/carbon/human, T)
	var/obj/item/pen/pen = allocate(/obj/item/pen, T)
	TEST_ASSERT(actor.put_in_hands(pen), "the writer holds a pen")
	var/text = "\[b\]Bold\[/b\] <i>raw</i> & \[u\]under\[/u\]\nline two \[field\]"
	var/obj/item/paper/prompted = allocate(/obj/item/paper, T)
	var/obj/item/paper/edited = allocate(/obj/item/paper, T)
	TEST_ASSERT(test_op_handler(prompted, "ui_act_write_end", actor), "the prompt path handles the append")
	test_answer(actor, html_encode(text))
	TEST_ASSERT(test_op_handler(edited, "ui_act_write_text", actor, null, "end", text), "the raw editor action handles the append")
	TEST_ASSERT(length(prompted.info) > 0, "the prompt path wrote something")
	TEST_ASSERT_EQUAL(edited.info, prompted.info, "the stored paper text is the same")
	TEST_ASSERT_EQUAL(edited.fields, prompted.fields, "the field count is the same")
	TEST_ASSERT_EQUAL(edited.free_space, prompted.free_space, "the space used is the same")
	TEST_ASSERT(findtext(edited.info, "&lt;i&gt;raw"), "typed markup stays encoded")
	var/before = edited.info
	TEST_ASSERT(test_op_handler(edited, "ui_act_write_text", actor, null, "end", ""), "empty text is accepted and ignored")
	TEST_ASSERT_EQUAL(edited.info, before, "empty text writes nothing")
	TEST_ASSERT(!test_op_handler(edited, "ui_act_write_text", actor, null, "x<", "hi"), "a bad id is refused")
