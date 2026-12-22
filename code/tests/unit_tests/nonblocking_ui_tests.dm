// Opening a tgui window never sleeps its caller, and a file is asked for like any other prompt (doc/rewrite/proposals/nonblocking_ui.md).

/// Collect messages that would have gone to the page.
/datum/tgui_window/stub
	var/list/sent = list()

/datum/tgui_window/stub/reachable()
	return TRUE

/datum/tgui_window/stub/deliver(message as text)
	sent += message

/datum/unit_test/tgui_window_open_does_not_sleep
/datum/unit_test/tgui_window_open_does_not_sleep/Run()
	test_driver_begin()
	var/datum/tgui_window/stub/W = allocate(/datum/tgui_window/stub, null, TGUI_WINDOW_ID(1), TRUE)
	W.initialize(strict_mode = TRUE)
	TEST_ASSERT(W.native_shell, "a pooled MAIN targets its browser child")
	TEST_ASSERT(!after_pending(W, "ready_watch"), "the dedicated page watch does not run on pooled shells")
	TEST_ASSERT_EQUAL(W.status, TGUI_WINDOW_LOADING, "page readiness is independent")
	W.send_message("update", list("hello" = "world"))
	W.send_message("update", list("second" = 1))
	TEST_ASSERT_EQUAL(length(W.sent), 0, "the page has not yet reported ready")
	W.became_ready()
	TEST_ASSERT_EQUAL(W.status, TGUI_WINDOW_READY, "the page's ready is taken")
	TEST_ASSERT_EQUAL(length(W.sent), 2, "both held messages are delivered")
	TEST_ASSERT_NULL(W.message_queue, "and the queue is empty")
	TEST_ASSERT(findtext(W.sent[1], "hello"), "in the order they were sent")
	W.send_message("update", list("third" = 1))
	TEST_ASSERT_EQUAL(length(W.sent), 3, "afterwards a message goes straight through")
	test_driver_end()

/datum/unit_test/tgui_window_open_stale_and_timeout
/datum/unit_test/tgui_window_open_stale_and_timeout/Run()
	test_driver_begin()
	var/datum/tgui_window/stub/W = allocate(/datum/tgui_window/stub, null, "mapwindow.tooltip", FALSE)
	W.initialize()
	TEST_ASSERT(!W.native_shell, "a dedicated browser takes output directly")
	TEST_ASSERT(after_pending(W, "ready_watch"), "the dedicated page is watched immediately")
	W.send_message("update", list("kept" = 1))
	var/old_document = W.document_id
	test_time(TGUI_READY_WATCH + 1 SECOND)
	TEST_ASSERT(W.document_id != old_document, "a silent page is replaced after the ready timeout")
	W.on_message("ready", list(), list("document_id" = old_document))
	TEST_ASSERT_EQUAL(W.status, TGUI_WINDOW_LOADING, "the obsolete page cannot claim the queue")
	TEST_ASSERT_EQUAL(length(W.sent), 0, "a stale ready does not deliver the pending update")
	W.on_message("ready", list(), list("document_id" = W.document_id))
	TEST_ASSERT_EQUAL(length(W.sent), 1, "the replacement receives the pending update once")
	TEST_ASSERT(!after_pending(W, "ready_watch"), "ready cancels the page timeout")
	W.initialize()
	W.send_raw_message("discard")
	W.close(can_be_suspended = FALSE)
	TEST_ASSERT(!after_pending(W, "ready_watch"), "closing cancels the page timeout")
	TEST_ASSERT_NULL(W.message_queue, "closing drops pending updates")
	W.on_message("ready", list(), list("document_id" = W.document_id))
	TEST_ASSERT_EQUAL(W.status, TGUI_WINDOW_CLOSED, "a late ready cannot revive the closed window")
	TEST_ASSERT_EQUAL(length(W.sent), 1, "no updates escape after close")
	test_driver_end()

/// The owner of a file prompt: records what its handler saw.
/datum/file_prompt_owner
	var/list/outcomes = list()
	var/list/values = list()

/datum/file_prompt_owner/proc/done(datum/act/request/A) as null
	outcomes += A.request.outcome
	values += list(A.request.value)

/datum/unit_test/prompt_file_answers_and_refuses
/datum/unit_test/prompt_file_answers_and_refuses/Run()
	test_driver_begin()
	var/datum/file_prompt_owner/owner = allocate(/datum/file_prompt_owner)
	var/mob/living/carbon/human/actor = allocate(/mob/living/carbon/human)
	var/datum/request/R = open_request(owner, /datum/prompt/file, TYPE_PROC_REF(/datum/file_prompt_owner, done), answerer = actor, extensions = list("js"), max_bytes = 100000)
	TEST_ASSERT_NOTNULL(R, "a file prompt opens")
	test_answer(actor, 5)
	TEST_ASSERT(R.is_open(), "something that is not a file is refused and the question stays open")
	test_answer(actor, 'html/changelog.js')
	TEST_ASSERT(!R.is_open(), "a file of an accepted extension answers it")
	TEST_ASSERT_EQUAL(R.outcome, REQ_ANSWERED, "as answered")
	TEST_ASSERT(isfile(R.value), "the answer is the file")
	TEST_ASSERT_EQUAL(length(owner.outcomes), 1, "the handler ran once")
	// An extension the prompt does not accept, and a file over the size cap, are refused.
	var/datum/request/picky = open_request(owner, /datum/prompt/file, TYPE_PROC_REF(/datum/file_prompt_owner, done), answerer = actor, extensions = list("png"))
	test_answer(actor, 'html/changelog.js')
	TEST_ASSERT(picky.is_open(), "a file of another extension is refused")
	test_answer(actor, null, REQ_CANCELLED)
	TEST_ASSERT_EQUAL(picky.outcome, REQ_CANCELLED, "a dismissed dialog cancels it")
	var/datum/request/tiny = open_request(owner, /datum/prompt/file, TYPE_PROC_REF(/datum/file_prompt_owner, done), answerer = actor, max_bytes = 1)
	test_answer(actor, 'html/changelog.js')
	TEST_ASSERT(tiny.is_open(), "a file over the size cap is refused")
	test_answer(actor, null, REQ_CANCELLED)
	test_driver_end()
