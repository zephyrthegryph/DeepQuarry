/// The staff request form is one op with four questions (asks() steps): "No" or closing the first ends it, nothing is sent.
/datum/unit_test/interim_fax_request_actor_cancel/Run()
	test_driver_begin()
	check_native_confirmation()
	test_driver_end()

/datum/unit_test/interim_fax_request_actor_cancel/proc/check_native_confirmation() as null
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/actor = allocate(/mob/living/carbon/human, T)
	var/obj/machinery/photocopier/faxmachine/fax = allocate(/obj/machinery/photocopier/faxmachine, T)
	SSjob.last_role_request_at = 0
	TEST_ASSERT_NULL(SSrequests.open_for(actor), "the real actor starts without an unrelated question")
	test_menu(actor, fax, "send_automated_staff_request")
	var/datum/prompt/choice/fax_role_request/asked = SSrequests.open_for(actor)
	TEST_ASSERT(istype(asked), "the menu's staff request opens the confirmation")
	TEST_ASSERT_EQUAL(asked.answerer, actor, "the actor answers its confirmation")
	TEST_ASSERT_EQUAL(asked.title, "Confirmation", "the original confirmation title is retained")
	TEST_ASSERT(asked.buttons, "the confirmation uses the original alert buttons")
	test_answer(actor, "No")
	TEST_ASSERT_NULL(SSrequests.open_for(actor), "No ends the request without asking a job")
	TEST_ASSERT(!SSjob.last_role_request_at, "No cannot update the transmission timestamp")
	TEST_ASSERT(!fax.sendcooldown, "No does not begin a fax-send cooldown")
	test_menu(actor, fax, "send_automated_staff_request")
	asked = SSrequests.open_for(actor)
	TEST_ASSERT(istype(asked), "the menu can open a fresh confirmation")
	test_answer(actor, null, REQ_CANCELLED)
	TEST_ASSERT_NULL(SSrequests.open_for(actor), "closing retires the confirmation")
	TEST_ASSERT(!SSjob.last_role_request_at, "closing cannot transmit a staffing request")
