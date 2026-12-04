// Non-combat feedback written in the danger class carries an explicit chat type, so it is filed under Warnings and not the Combat Log (the panel
// sorts an untyped line by its span class, and danger is the Combat Log's). The helpers that deliver a line take that type.

/// act_message(chat_type =) reaches the actor's own line, and an untyped call stays untyped.
/datum/unit_test/dq_danger_act_message_types/Run()
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	test_chat_clear()
	act_message(user, null, MSG_SELF(span_danger("You feel a test jolt.")), chat_type = MESSAGE_TYPE_WARNING)
	act_message(user, null, MSG_SELF(span_danger("You swing at nothing.")))
	var/list/kinds = test_chat_types_of(user)
	TEST_ASSERT_EQUAL(length(kinds), 2, "both lines reached the actor: [jointext(test_chat_of(user), " | ")]")
	TEST_ASSERT_EQUAL(kinds[1], MESSAGE_TYPE_WARNING, "the typed line is a Warning")
	TEST_ASSERT_NULL(kinds[2], "an untyped danger line is left to the panel (the Combat Log)")

/// visible_message(chat_type =) reaches the actor's self line through show_message().
/datum/unit_test/dq_danger_visible_message_types/Run()
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	test_chat_clear()
	user.visible_message(span_danger("\The [user] twitches."), span_danger("You twitch."), chat_type = MESSAGE_TYPE_WARNING)
	var/list/kinds = test_chat_types_of(user)
	TEST_ASSERT(length(kinds) >= 1, "the actor was shown the self line")
	TEST_ASSERT_EQUAL(kinds[1], MESSAGE_TYPE_WARNING, "the self line carries the Warning type")

/// A pain message (an illness or an injury hurting, not a fight) is a Warning.
/datum/unit_test/dq_danger_pain_is_warning/Run()
	var/mob/living/carbon/human/victim = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	test_chat_clear()
	victim.custom_pain("Test pain.", 1, TRUE)
	var/list/kinds = test_chat_types_of(victim)
	TEST_ASSERT_EQUAL(length(kinds), 1, "the pain message was shown: [jointext(test_chat_of(victim), " | ")]")
	TEST_ASSERT_EQUAL(kinds[1], MESSAGE_TYPE_WARNING, "pain is filed under Warnings")
