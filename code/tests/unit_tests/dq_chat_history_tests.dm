// A client's recent chat messages (code/library/ui/tgchat/chat_history.dm): kept in order, found for a resend, replayed after a sequence,
// and only the newest CHAT_HISTORY_SIZE kept.
/datum/unit_test/dq_chat_history_ring
/datum/unit_test/dq_chat_history_ring/Run()
	var/datum/chat_history/history = new
	TEST_ASSERT_EQUAL(length(history.since(-1)), 0, "nothing kept before the first message")
	for(var/sequence in 0 to 9)
		history.keep(sequence, "message [sequence]")
	TEST_ASSERT_EQUAL(history.find(4), "message 4", "a kept message is found for a resend")
	TEST_ASSERT_NULL(history.find(10), "a message never sent is not")
	TEST_ASSERT_NULL(history.find(-1), "nor a nonsense sequence")
	TEST_ASSERT_EQUAL(jointext(history.since(6), ","), "message 7,message 8,message 9", "a moved window gets what came after what it showed, oldest first")
	for(var/i in 1 to CHAT_RELIABILITY_MAX_RESENDS + 1)
		TEST_ASSERT(history.take_resend(4), "a lost message is resent a few times")
	TEST_ASSERT(!history.take_resend(4), "then given up on")
	TEST_ASSERT(!history.take_resend(99), "a message not kept is never resent")
	// Past the ring's size the oldest go, and what is left stays in order.
	for(var/sequence in 10 to CHAT_HISTORY_SIZE + 24)
		history.keep(sequence, "message [sequence]")
	TEST_ASSERT_NULL(history.find(0), "the oldest message was overwritten")
	var/list/all = history.since(-1)
	TEST_ASSERT_EQUAL(length(all), CHAT_HISTORY_SIZE, "the ring keeps exactly its size")
	TEST_ASSERT_EQUAL(all[1], "message 25", "starting at the oldest still kept")
	TEST_ASSERT_EQUAL(all[length(all)], "message [CHAT_HISTORY_SIZE + 24]", "and ending at the newest")

// to_chat() gives a bare sentence the Info category (chat_resolve_type); a named type stays, and markup is left for the panel to sort.
/datum/unit_test/dq_chat_type_resolved
/datum/unit_test/dq_chat_type_resolved/Run()
	TEST_ASSERT_EQUAL(chat_resolve_type(null, "A plain sentence.", null), MESSAGE_TYPE_INFO, "a bare sentence is Info")
	TEST_ASSERT_EQUAL(chat_resolve_type(null, null, "Plain text."), MESSAGE_TYPE_INFO, "so is plain text")
	TEST_ASSERT_EQUAL(chat_resolve_type(MESSAGE_TYPE_RADIO, "A plain sentence.", null), MESSAGE_TYPE_RADIO, "a named type is kept")
	TEST_ASSERT_NULL(chat_resolve_type(null, "<span class='say'>hi</span>", null), "markup is sorted by the panel")
	TEST_ASSERT_EQUAL(MESSAGE_TYPE_CHATPRINT, "chatprint", "the chat print type matches the panel's")

// A message's chat type travels with it through to_chat(), act_message() and visible_message(): the danger audit types non-combat lines
// (chat_type = MESSAGE_TYPE_WARNING) so the span_danger class no longer files them in the Combat Log.
/datum/unit_test/dq_chat_type_routed
/datum/unit_test/dq_chat_type_routed/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, T)
	test_chat_clear()
	to_chat(user, span_danger("to_chat line"), type = MESSAGE_TYPE_WARNING)
	act_message(user, null, self = span_danger("act_message self line"), chat_type = MESSAGE_TYPE_WARNING)
	user.visible_message(span_danger("others line"), span_danger("visible_message self line"), chat_type = MESSAGE_TYPE_WARNING)
	user.visible_message(span_danger("others line"), span_danger("untyped self line"))
	var/list/texts = test_chat_of(user)
	var/list/types = test_chat_types_of(user)
	TEST_ASSERT_EQUAL(length(texts), 4, "four lines reached the mob: [jointext(texts, " | ")]")
	TEST_ASSERT_EQUAL(types[1], MESSAGE_TYPE_WARNING, "to_chat keeps its type")
	TEST_ASSERT_EQUAL(types[2], MESSAGE_TYPE_WARNING, "act_message's self line keeps its type")
	TEST_ASSERT_EQUAL(types[3], MESSAGE_TYPE_WARNING, "visible_message's self line keeps its type")
	TEST_ASSERT_NULL(types[4], "a call with no type leaves the panel to file the line by its class")
