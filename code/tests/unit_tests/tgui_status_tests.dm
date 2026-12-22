// The tgui transport does not poll: a window's status is re-checked when something that decides it changes
// (the user or the host moves, the user's stat/status/client/conditions change, a participant is deleted), a
// window that never reports ready is closed by one timer, and data changes are published by their producers.

/// A window with no browser: its status is the user's range to the host and consciousness, and it records what
/// the transport did to it instead of talking to a client.
/datum/tgui/status_probe
	var/probe_closed = 0
	var/probe_sent = 0
	var/probe_range = 1

/datum/tgui/status_probe/loading/send_full_update(custom_data, force as num)
	probe_sent++

/datum/unit_test/engine/tgui_pending_snapshot
/datum/unit_test/engine/tgui_pending_snapshot/run_engine(list/made /*: list(/datum) */)
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/obj/item/host = allocate(/obj/item, run_loc_floor_bottom_left)
	for(var/ack in list("ready", "ping/reply"))
		var/datum/tgui/status_probe/loading/ui = new(user, host, "Probe")
		ui.send_update()
		ui.send_update()
		TEST_ASSERT(ui.view_stale, "a push before [ack] is owed")
		ui.on_message(ack, list(), list())
		TEST_ASSERT_EQUAL(ui.probe_sent, 1, "one current snapshot fulfills both pushes")
		TEST_ASSERT(!ui.view_stale, "the snapshot is no longer owed")
		ui.on_message("ping/reply", list(), list())
		TEST_ASSERT_EQUAL(ui.probe_sent, 1, "another ping cannot replay the same updates")
		qdel(ui)

/datum/tgui/status_probe/ui_participants_alive()
	if(QDELETED(user) || QDELETED(src_object()))
		close()
		return FALSE
	return TRUE

/datum/tgui/status_probe/process_status()
	var/prev_status = status
	if(user.stat)
		status = STATUS_DISABLED
	else if(get_dist(user, src_object()) > probe_range)
		status = STATUS_CLOSE
	else
		status = STATUS_INTERACTIVE
	return prev_status != status

/datum/tgui/status_probe/send_status_update()
	probe_sent++

/datum/tgui/status_probe/close(can_be_suspended = TRUE as num, logout = FALSE as num)
	if(closing)
		return
	closing = TRUE
	probe_closed++

/// What the kernel does between a change and the next frame: the observers run at the drain, the queued checks in phase R.
/proc/status_settle() as null
	rx_drain()
	ui_push_flush()

/datum/unit_test/engine/tgui_status_user_leaving_range_closes
/datum/unit_test/engine/tgui_status_user_leaving_range_closes/run_engine(list/made /*: list(/datum) */)
	var/turf/start = run_loc_floor_bottom_left
	var/turf/far = locate(start.x + 4, start.y, start.z)
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, start)
	var/obj/item/host = allocate(/obj/item, start)
	var/datum/tgui/status_probe/ui = new(user, host, "Probe")
	ui.status_watch()
	status_settle()
	TEST_ASSERT_EQUAL(ui.probe_closed, 0, "a user next to the host keeps the window")
	user.forceMove(far)
	status_settle()
	TEST_ASSERT_EQUAL(ui.probe_closed, 1, "walking out of range closes the window without any poll")
	qdel(ui)

/datum/unit_test/engine/tgui_status_host_moving_closes
/datum/unit_test/engine/tgui_status_host_moving_closes/run_engine(list/made /*: list(/datum) */)
	var/turf/start = run_loc_floor_bottom_left
	var/turf/far = locate(start.x + 4, start.y, start.z)
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, start)
	var/obj/item/host = allocate(/obj/item, start)
	var/datum/tgui/status_probe/ui = new(user, host, "Probe")
	ui.status_watch()
	host.forceMove(far)
	status_settle()
	TEST_ASSERT_EQUAL(ui.probe_closed, 1, "the host being carried away closes the window")
	qdel(ui)

/datum/unit_test/engine/tgui_status_unconscious_user_is_told
/datum/unit_test/engine/tgui_status_unconscious_user_is_told/run_engine(list/made /*: list(/datum) */)
	var/turf/start = run_loc_floor_bottom_left
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, start)
	var/obj/item/host = allocate(/obj/item, start)
	var/datum/tgui/status_probe/ui = new(user, host, "Probe")
	ui.status_watch()
	status_settle()
	TEST_ASSERT_EQUAL(ui.probe_sent, 0, "nothing changed: nothing is sent")
	user.set_stat(UNCONSCIOUS)
	status_settle()
	TEST_ASSERT_EQUAL(ui.status, STATUS_DISABLED, "knocked out: the window is disabled")
	TEST_ASSERT_EQUAL(ui.probe_sent, 1, "the new status is sent once")
	status_settle()
	TEST_ASSERT_EQUAL(ui.probe_sent, 1, "and not again while it holds")
	qdel(ui)

/datum/unit_test/engine/tgui_status_deleted_user_closes
/datum/unit_test/engine/tgui_status_deleted_user_closes/run_engine(list/made /*: list(/datum) */)
	var/turf/start = run_loc_floor_bottom_left
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, start)
	var/obj/item/host = allocate(/obj/item, start)
	var/datum/tgui/status_probe/ui = new(user, host, "Probe")
	ui.status_watch()
	qdel(user)
	status_settle()
	TEST_ASSERT_EQUAL(ui.probe_closed, 1, "deleting the user closes the window")
	qdel(ui)

/datum/unit_test/engine/tgui_ping_timeout_closes_zombie
/datum/unit_test/engine/tgui_ping_timeout_closes_zombie/run_engine(list/made /*: list(/datum) */)
	var/turf/start = run_loc_floor_bottom_left
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, start)
	var/obj/item/host = allocate(/obj/item, start)
	var/datum/tgui/status_probe/zombie = new(user, host, "Probe")
	var/datum/tgui/status_probe/answered = new(user, host, "Probe")
	zombie.arm_ping_timeout()
	answered.arm_ping_timeout()
	answered.on_message("ping/reply", list(), list())
	scheduler_advance(TGUI_PING_TIMEOUT / 10 + 1)
	TEST_ASSERT_EQUAL(zombie.probe_closed, 1, "a window that never reported ready is closed by its timer")
	TEST_ASSERT_EQUAL(answered.probe_closed, 0, "a window that answered cancelled its timer")
	qdel(zombie)
	qdel(answered)

/// A column window whose column page is a given window (a test has no client, so no chat panel).
/datum/tgui_window/column_part/hosted
	var/datum/tgui_window/host_window

/datum/tgui_window/column_part/hosted/host()
	return host_window

/datum/tgui_window/column_part/hosted/reachable()
	return !!host_window

/// A column window cannot answer before its column page has loaded: its ping timer waits for the page, then counts as any window's does.
/datum/unit_test/engine/tgui_ping_timeout_waits_for_column_page
/datum/unit_test/engine/tgui_ping_timeout_waits_for_column_page/run_engine(list/made /*: list(/datum) */)
	var/turf/start = run_loc_floor_bottom_left
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, start)
	var/obj/item/host = allocate(/obj/item, start)
	var/datum/tgui_window/page = new(null, "column-page")
	page.status = TGUI_WINDOW_LOADING
	var/datum/tgui_window/column_part/hosted/part = new(null, "column-part")
	part.host_window = page
	var/datum/tgui/status_probe/ui = new(user, host, "Probe", null, null, null, null, part)
	ui.arm_ping_timeout()
	scheduler_advance(TGUI_COLUMN_PING_TIMEOUT / 10 + 1)
	TEST_ASSERT_EQUAL(ui.probe_closed, 0, "a column window is not a zombie while its column page is still loading")
	scheduler_advance(TGUI_COLUMN_PING_TIMEOUT / 10 + 1)
	TEST_ASSERT_EQUAL(ui.probe_closed, 0, "nor at the next check while the page still loads")
	page.status = TGUI_WINDOW_READY
	scheduler_advance(TGUI_COLUMN_PING_TIMEOUT / 10 + 1)
	TEST_ASSERT_EQUAL(ui.probe_closed, 1, "once the page has loaded, a window that never answered is closed")
	qdel(ui)
	qdel(part)
	qdel(page)

/// The column page reloads and opens the window again with a new document: the timer of the first document must not kill the second,
/// which has had no time of its own.
/datum/unit_test/engine/tgui_ping_timeout_times_the_current_document
/datum/unit_test/engine/tgui_ping_timeout_times_the_current_document/run_engine(list/made /*: list(/datum) */)
	var/turf/start = run_loc_floor_bottom_left
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, start)
	var/obj/item/host = allocate(/obj/item, start)
	var/datum/tgui_window/page = new(null, "column-page")
	page.status = TGUI_WINDOW_READY
	var/datum/tgui_window/column_part/hosted/part = new(null, "column-part")
	part.host_window = page
	var/datum/tgui/status_probe/ui = new(user, host, "Probe", null, null, null, null, part)
	part.acquire_lock(ui, null)
	part.document_id = "first-document"
	ui.arm_ping_timeout()
	scheduler_advance(TGUI_COLUMN_PING_TIMEOUT / 10 - 1)
	part.initialize()
	TEST_ASSERT(part.document_id != "first-document", "the window was opened again with a new document")
	scheduler_advance(2)
	TEST_ASSERT_EQUAL(ui.probe_closed, 0, "the first document's timer does not kill the new document")
	scheduler_advance(TGUI_COLUMN_PING_TIMEOUT / 10 + 1)
	TEST_ASSERT_EQUAL(ui.probe_closed, 1, "the new document gets its own time, and is closed once that passes unanswered")
	qdel(ui)
	qdel(part)
	qdel(page)

/// What the column page sends for a window (`col/msg {wid, type: ready}`, handed to the window by column_route()) answers the window's
/// current document: it marks the window answered and ends its timer, while a ready that names a document the window has left changes nothing.
/datum/unit_test/engine/tgui_column_ready_answers_the_current_document
/datum/unit_test/engine/tgui_column_ready_answers_the_current_document/run_engine(list/made /*: list(/datum) */)
	var/turf/start = run_loc_floor_bottom_left
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, start)
	var/obj/item/host = allocate(/obj/item, start)
	var/datum/tgui_window/page = new(null, "column-page")
	page.status = TGUI_WINDOW_READY
	var/datum/tgui_window/column_part/hosted/part = new(null, "column-part")
	part.host_window = page
	var/datum/tgui/status_probe/ui = new(user, host, "Probe", null, null, null, null, part)
	part.acquire_lock(ui, null)
	// A closed window deliberately ignores ready, even with a matching token.
	part.initialize()
	TEST_ASSERT_EQUAL(part.status, TGUI_WINDOW_LOADING, "the child is waiting for its own ready")
	part.on_message("ready", list(), list("document_id" = "column-part-0-0"))
	TEST_ASSERT(!ui.initialized, "a ready that names a document the window has left does not answer the current one")
	part.on_message("ready", list(), list("document_id" = part.document_id))
	TEST_ASSERT(ui.initialized, "a ready for the current document marks the window answered")
	scheduler_advance(TGUI_COLUMN_PING_TIMEOUT / 10 + 1)
	TEST_ASSERT_EQUAL(ui.ping_rounds, 0, "an answered window is not timed out")
	TEST_ASSERT_EQUAL(ui.probe_closed, 0, "nor closed")
	qdel(ui)
	qdel(part)
	qdel(page)

/// The stat panel and the chat are never closed by the zombie timer, a status check or a page's suspend: the timer opens them in the
/// page again, each round later than the last, until they answer.
/datum/unit_test/engine/tgui_core_columns_are_never_closed
/datum/unit_test/engine/tgui_core_columns_are_never_closed/run_engine(list/made /*: list(/datum) */)
	var/turf/start = run_loc_floor_bottom_left
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, start)
	var/obj/item/host = allocate(/obj/item, start)
	var/datum/tgui_window/page = new(null, "column-page")
	page.status = TGUI_WINDOW_READY
	var/list/cores = list()
	var/list/documents = list()
	for(var/interface in list("StatPanel", "Chat"))
		var/datum/tgui_window/column_part/hosted/part = new(null, "core-[interface]")
		part.host_window = page
		var/datum/tgui/status_probe/ui = new(user, host, interface, null, null, null, null, part)
		part.acquire_lock(ui, null)
		// The timeout reopens only a previously initialized document.
		part.initialize()
		documents[interface] = part.document_id
		cores[interface] = ui
	// The rounds fall at 10 s, then 20 s and 30 s later (the backoff doubles up to its cap).
	var/list/waits = list(TGUI_COLUMN_PING_TIMEOUT / 10 + 1, TGUI_COLUMN_PING_TIMEOUT / 10 * 2, TGUI_PING_BACKOFF_MAX / 10)
	for(var/round in 1 to 3)
		scheduler_advance(waits[round])
		for(var/interface in cores)
			var/datum/tgui/status_probe/ui = cores[interface]
			TEST_ASSERT_EQUAL(ui.probe_closed, 0, "the zombie timer never closes [interface] (round [round])")
			TEST_ASSERT_EQUAL(ui.ping_rounds, round, "[interface] is opened again each round that finds it unanswered")
			TEST_ASSERT(ui.window().document_id != documents[interface], "[interface] was opened in the page again with a new document")
			documents[interface] = ui.window().document_id
	for(var/interface in cores)
		var/datum/tgui/status_probe/ui = cores[interface]
		user.forceMove(locate(start.x + 5, start.y, start.z))
		ui.process()
		TEST_ASSERT_EQUAL(ui.probe_closed, 0, "a status check out of range does not close [interface]")
		TEST_ASSERT_EQUAL(ui.on_message("suspend", list(), list()), TRUE, "a suspend is consumed")
		TEST_ASSERT_EQUAL(ui.probe_closed, 0, "a suspend from the page does not close [interface]")
		ui.on_message("ready", list(), list())
		TEST_ASSERT_EQUAL(ui.ping_rounds, 0, "an answer ends the backoff")
	for(var/interface in cores)
		var/datum/tgui/status_probe/ui = cores[interface]
		var/datum/tgui_window/part = ui.window()
		qdel(ui)
		qdel(part)
	qdel(page)

/// No timed data refresh is registered, even for an open instrument.
/datum/unit_test/tgui_idle_has_no_fires/Run()
	TEST_ASSERT(!kernel().work_by_key["[/datum/system/tgui]:refresh_autoupdating"], "periodic monitor loop still registered")
	TEST_ASSERT(!kernel().work_by_key["[/datum/system/tgui]:refresh_instruments"], "periodic helm loop still registered")

/datum/tgui/test_probe/interactive
	var/rebinds = 0 as num

/datum/tgui/test_probe/interactive/ui_participants_alive()
	return TRUE

/datum/tgui/test_probe/interactive/status_watch()
	rebinds++
	return ..()

/datum/tgui/test_probe/interactive/send_update(custom_data, force as num)
	probe_pushes++

/datum/tgui/test_probe/interactive/process_status()
	status = STATUS_INTERACTIVE
	return FALSE

/datum/unit_test/tgui_instrument_publication/Run()
	test_driver_begin()
	var/mob/user = allocate(/mob, run_loc_floor_bottom_left)
	var/obj/item/host = allocate(/obj/item, run_loc_floor_bottom_left)
	var/datum/tgui/test_probe/interactive/ui = new(user, host, "ShuttleControl")
	SStgui.on_open(ui)
	test_time(1 SECOND)
	var/before = ui.probe_pushes
	test_time(1 SECOND)
	TEST_ASSERT_EQUAL(ui.probe_pushes, before, "an idle chart did work")
	flight_charts_changed()
	flight_charts_changed()
	test_time(1 SECOND)
	TEST_ASSERT_EQUAL(ui.probe_pushes, before + 1, "a chart change must coalesce and reach the viewer")
	var/initial_rebinds = ui.rebinds
	ui.dependencies_changed(host, null)
	ui.dependencies_changed(host, null)
	test_time(1 SECOND)
	TEST_ASSERT_EQUAL(ui.rebinds, initial_rebinds + 1, "a replacement burst must rebind once")
	ui.dependencies_changed(host, null)
	ui.push_reply()
	test_time(1 SECOND)
	TEST_ASSERT_EQUAL(ui.rebinds, initial_rebinds + 2, "a synchronous reply dropped the pending rebind")
	var/delivered = ui.probe_pushes
	ui.status_unwatch()
	SStgui.on_close(ui)
	flight_charts_changed()
	test_time(1 SECOND)
	TEST_ASSERT_EQUAL(ui.probe_pushes, delivered, "a closed chart received an update")
	qdel(ui)
	test_driver_end()

/// A dedicated window with no client that counts how often its page was sent again (each send is a new document).
/datum/tgui_window/resend_probe
	var/resent = 0

/datum/tgui_window/resend_probe/reachable()
	return TRUE

/datum/tgui_window/resend_probe/reinitialize()
	resent++
	document_id = "[id]-resent-[resent]"

/// The login sequence of the log that left the chat column grey (round-23.30.42): the column page is opened, opened again, the first
/// document's ready arrives while the second is still opening, and the second's ready after a third was sent. A stale ready is the normal
/// case for a page replaced within moments, not a failed load: it sends nothing. Only the silent-page watch sends the page again, once.
/datum/unit_test/engine/tgui_stale_ready_never_resends_the_page
/datum/unit_test/engine/tgui_stale_ready_never_resends_the_page/run_engine(list/made /*: list(/datum) */)
	var/datum/tgui_window/resend_probe/window = new(null, "resend-probe")
	window.status = TGUI_WINDOW_LOADING
	window.document_id = "resend-probe-3"
	window.on_message("ready", list(), list("document_id" = "resend-probe-1"))
	TEST_ASSERT_EQUAL(window.resent, 0, "a stale ready arms the missing watch without resending")
	TEST_ASSERT(after_pending(window, "ready_watch"), "the watch is armed for the silent document")
	window.on_message("ready", list(), list("document_id" = "resend-probe-1"))
	TEST_ASSERT_EQUAL(window.resent, 0, "another stale ready leaves the watch alone")
	scheduler_advance(TGUI_READY_WATCH / 10 - 0.5)
	TEST_ASSERT_EQUAL(window.resent, 0, "nothing is sent before the watch's first delay")
	scheduler_advance(1)
	TEST_ASSERT_EQUAL(window.resent, 1, "the watch sends the silent page again once its first delay is up")
	window.on_message("ready", list(), list("document_id" = "resend-probe-3"))
	TEST_ASSERT_EQUAL(window.resent, 1, "the ready of the document the watch replaced sends nothing")
	window.on_message("ready", list(), list("document_id" = window.document_id))
	TEST_ASSERT_EQUAL(window.status, TGUI_WINDOW_READY, "a ready from the current document makes the window ready")
	TEST_ASSERT_EQUAL(window.ready_watch_rounds, 0, "a ready resets the watch's rounds")
	scheduler_advance(TGUI_READY_WATCH_MAX / 10 * 2)
	TEST_ASSERT_EQUAL(window.resent, 1, "the page was sent again at most once in the whole sequence")
	window.on_message("ready", list(), list("document_id" = "resend-probe-1"))
	TEST_ASSERT_EQUAL(window.resent, 1, "a stale ready on a window that answered sends nothing")
	qdel(window)

/// The chat column page (browseroutput) is a dedicated window: a page that says nothing after its open is sent again at 3, 6, 12 s and
/// then every 30 s, with no cap on rounds, on the world clock (the test clock: world.time itself is frozen in the test), until it reports ready.
/datum/unit_test/engine/tgui_dedicated_window_silence_is_watched
/datum/unit_test/engine/tgui_dedicated_window_silence_is_watched/run_engine(list/made /*: list(/datum) */)
	var/datum/tgui_window/resend_probe/window = new(null, SKIN_CHAT_BROWSER)
	window.status = TGUI_WINDOW_LOADING
	window.document_id = "[SKIN_CHAT_BROWSER]-1"
	var/frozen_world_time = world.time
	window.arm_ready_watch()
	var/list/gaps = list(3, 6, 12, 30, 30, 30)
	for(var/round in 1 to length(gaps))
		var/gap = gaps[round]
		scheduler_advance(gap - 0.5)
		TEST_ASSERT_EQUAL(window.resent, round - 1, "round [round]: nothing is sent before [gap] s have passed")
		scheduler_advance(0.5)
		TEST_ASSERT_EQUAL(window.resent, round, "round [round]: the silent page is sent again [gap] s after the last send")
		TEST_ASSERT_EQUAL(tgui_ready_watch_delay(round - 1), gap SECONDS, "the delay before round [round] is [gap] s")
	TEST_ASSERT_EQUAL(world.time, frozen_world_time, "the watch ran on the test clock with world.time frozen")
	window.on_message("ready", list(), list("document_id" = window.document_id))
	TEST_ASSERT(!after_pending(window, "ready_watch"), "a ready ends the watch")
	scheduler_advance(TGUI_READY_WATCH_MAX / 10 * 3)
	TEST_ASSERT_EQUAL(window.resent, length(gaps), "nothing is sent after the page answered")
	qdel(window)

/// Move the clock without draining the deadline wheel, as on a busy cold start.
/datum/unit_test/engine/tgui_overdue_watch_recovery
/datum/unit_test/engine/tgui_overdue_watch_recovery/run_engine(list/made /*: list(/datum) */)
	var/datum/time_scheduler/sched = time_scheduler()
	var/datum/tgui_window/resend_probe/window = new(null, SKIN_LOBBY_BROWSER)
	window.status = TGUI_WINDOW_LOADING
	window.document_id = "[SKIN_LOBBY_BROWSER]-1"
	window.arm_ready_watch()
	sched.manual_time += TGUI_READY_WATCH - 1
	window.recover_overdue_ready_watch()
	TEST_ASSERT_EQUAL(window.resent, 0, "maintenance leaves a watch alone before it is due")
	sched.manual_time += 2
	window.recover_overdue_ready_watch()
	TEST_ASSERT_EQUAL(window.resent, 1, "an overdue page recovers before the wheel catches up")
	TEST_ASSERT_EQUAL(after_left(window, "ready_watch"), tgui_ready_watch_delay(1), "the replacement keeps the normal backoff")
	window.recover_overdue_ready_watch()
	scheduler_advance(1)
	TEST_ASSERT_EQUAL(window.resent, 1, "a second pass and the old wheel entry cannot resend again")
	sched.manual_time += tgui_ready_watch_delay(1)
	window.on_message("ready", list(), list("document_id" = window.document_id))
	window.recover_overdue_ready_watch()
	scheduler_advance(1)
	TEST_ASSERT_EQUAL(window.resent, 1, "ready wins even when the watch was already overdue")
	TEST_ASSERT(!after_pending(window, "ready_watch"), "the recovered document has no pending watch after ready")
	qdel(window)

/// A window that counts its opens instead of talking to a client.
/datum/tgui_window/open_count_probe
	var/opens = 0

/datum/tgui_window/open_count_probe/reachable()
	return TRUE

/datum/tgui_window/open_count_probe/initialize(strict_mode = FALSE as num, fancy = FALSE as num, assets = list(), inline_html = "" as text, inline_js = "" as text, inline_css = "" as text)
	opens++
	initial_assets = assets
	status = TGUI_WINDOW_LOADING

/// One open of the column page per connection: client/New() applies the preferences (the UI scale one refreshes every window of the
/// session) before the panel's own initialize(). A window that was never given a page is not reopened, so the column page opens once.
/datum/unit_test/engine/tgui_column_page_opens_once_per_connection
/datum/unit_test/engine/tgui_column_page_opens_once_per_connection/run_engine(list/made /*: list(/datum) */)
	var/datum/tgui_window/open_count_probe/window = new(null, SKIN_CHAT_BROWSER)
	window.reinitialize()
	TEST_ASSERT_EQUAL(window.opens, 0, "a refresh before the panel opened its page opens nothing")
	window.initialize(strict_mode = TRUE, assets = list())
	TEST_ASSERT_EQUAL(window.opens, 1, "the panel's own initialize() is the one open")
	window.reinitialize()
	TEST_ASSERT_EQUAL(window.opens, 2, "a window that has a page is reopened by a refresh (Fix UI, the UI scale preference)")
	qdel(window)

/// A delayed button or a chunked command must never be delivered to the next
/// UI in a reused native slot. Out-of-order completions are accepted once.
/datum/unit_test/engine/tgui_native_commands
/datum/unit_test/engine/tgui_native_commands/run_engine(list/made /*: list(/datum) */)
	var/datum/tgui_window/window = new(null, TGUI_WINDOW_ID(TGUI_LOBBY_JOBS), TRUE)
	TEST_ASSERT_EQUAL(window.pool_index, TGUI_LOBBY_JOBS, "The lobby reservation names the jobs channel")
	window.generation = 3
	var/list/command = list("__window_generation" = 3, "__window_request" = 6, "job" = "Doctor")
	TEST_ASSERT(window.accept_command(command), "First command applies")
	TEST_ASSERT_EQUAL(length(command), 1, "Transport metadata never enters op args")
	TEST_ASSERT_EQUAL(command["job"], "Doctor", "The domain payload is unchanged")
	TEST_ASSERT(!window.accept_command(list("__window_generation" = 3, "__window_request" = 6)), "No duplicate")
	TEST_ASSERT(!window.accept_command(list("__window_generation" = 2, "__window_request" = 7)), "Prior generation refused")
	TEST_ASSERT(!window.accept_command(list("__window_generation" = 3, "__window_request" = 7.5)), "Malformed rejected")
	TEST_ASSERT(window.accept_command(list("__window_generation" = 3, "__window_request" = 7)), "Next command accepted")
	TEST_ASSERT(window.accept_command(list("__window_generation" = 3, "__window_request" = 4)), "Earlier chunk finishes once")
	TEST_ASSERT(!window.accept_command(list("__window_generation" = 3, "__window_request" = 4)), "Earlier duplicate refused")
	TEST_ASSERT(window.accept_command(list("__window_generation" = 3, "__window_request" = 32)), "Skip over old batch")
	TEST_ASSERT(!window.accept_command(list("__window_generation" = 3, "__window_request" = 6)), "Retired command refused")
	qdel(window)
