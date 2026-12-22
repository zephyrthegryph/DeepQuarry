// A deliberate cancel (closing the prompt, pressing Cancel) tells the player nothing; a timeout still does.

/obj/cancel_silent_fixture

CAPABILITIES(/obj/cancel_silent_fixture)
	op("ask_one", hand(), label("Ask"),
		asks(/datum/prompt/choice, fields = list("choices" = list("a"), "timeout" = REQUEST_NO_TIMEOUT), step = "pick"),
		then(PROC_REF(noop)))

/obj/cancel_silent_fixture/proc/noop(datum/act/op/A) as num
	return OP_OK

/datum/unit_test/cancel_is_silent

/datum/unit_test/cancel_is_silent/Run()
	var/obj/cancel_silent_fixture/subject = allocate(/obj/cancel_silent_fixture, containment_floor())
	var/mob/living/carbon/human/fixture_limits_actor/H = allocate(/mob/living/carbon/human/fixture_limits_actor, get_step(subject, WEST))
	var/datum/op_result/started = test_click(H, subject, null)
	TEST_ASSERT_EQUAL(started?.key, "ask_one", "the click opens the question")
	TEST_ASSERT(SSrequests.open_for(H), "the question is open")
	var/datum/op_result/result = test_answer(H, null, REQ_CANCELLED)
	TEST_ASSERT_EQUAL(result?.reason, /datum/msg/op/answer_no, "a cancel still ends the op with the answer_no reason")
	TEST_ASSERT_EQUAL(length(H.told), 0, "a cancelled question sends the player no message")

	test_click(H, subject, null)
	test_answer(H, null, REQ_TIMED_OUT)
	TEST_ASSERT_EQUAL(length(H.told), 1, "a timeout still tells the player")
	TEST_ASSERT_EQUAL(H.told[1], reason_text(/datum/msg/op/timed_out), "and says it timed out")
