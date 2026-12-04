// The window dock (doc/rewrite/proposals/window_system.md, code/library/ui/window_dock/window_dock.dm): a docked window off screen gets
// no data, a shown one catches up, the saved layout says which interfaces dock, and the panel's ids route only to the client's own
// docked windows.

/// A window with no browser whose status always holds: it counts the full updates it is sent.
/datum/tgui/dq_dock_probe
	var/probe_full = 0
	/// The dock messages that reached it from its page.
	var/list/probe_dock_messages = list()

/datum/tgui/dq_dock_probe/dock_message(type, list/payload)
	probe_dock_messages += type
	return ..()

/datum/tgui/dq_dock_probe/ui_participants_alive()
	return TRUE

/datum/tgui/dq_dock_probe/process_status()
	status = STATUS_INTERACTIVE
	return FALSE

/datum/tgui/dq_dock_probe/send_full_update(custom_data, force)
	if(view_hidden)
		view_stale = TRUE
		return
	probe_full++

/datum/tgui/dq_dock_probe/close(can_be_suspended = TRUE, logout = FALSE)
	closing = TRUE

/datum/unit_test/dq_window_dock_hidden_gets_no_push
/datum/unit_test/dq_window_dock_hidden_gets_no_push/Run()
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/obj/item/host = allocate(/obj/item, run_loc_floor_bottom_left)
	var/datum/tgui/dq_dock_probe/ui = new(user, host, "Probe")
	ui.docked = TRUE
	ui.dock_hide(TRUE)
	var/before = GLOB.ui_push_count
	TEST_ASSERT(!ui.push_coalesced(UI_PUSH_DATA), "a hidden window's data push does not go out")
	TEST_ASSERT(!ui.push_coalesced(UI_PUSH_INTERACT), "nor does a re-run of its interact")
	TEST_ASSERT_EQUAL(GLOB.ui_push_count, before, "no ui_data() ran for it")
	TEST_ASSERT(ui.view_stale, "it is owed an update")
	ui.send_full_update()
	TEST_ASSERT_EQUAL(ui.probe_full, 0, "a full update waits too")
	ui.dock_hide(FALSE)
	TEST_ASSERT_EQUAL(ui.probe_full, 1, "shown again, it gets one full update")
	TEST_ASSERT(!ui.view_stale, "and owes nothing")
	ui.dock_hide(FALSE)
	TEST_ASSERT_EQUAL(ui.probe_full, 1, "showing a shown window sends nothing")
	ui.dock_hide(TRUE)
	ui.dock_hide(FALSE)
	TEST_ASSERT_EQUAL(ui.probe_full, 1, "hidden and shown with nothing owed: nothing sent")
	qdel(ui)

/datum/unit_test/dq_window_dock_saved_layout
/datum/unit_test/dq_window_dock_saved_layout/Run()
	var/list/wanted = window_dock_wanted(@'{"APC":{"dock":true,"group":"g1"},"Vending":{"dock":false,"group":"g2"},"Junk":4}')
	TEST_ASSERT(wanted["APC"], "a docked interface starts docked")
	TEST_ASSERT(!wanted["Vending"], "a floated one does not")
	TEST_ASSERT(!wanted["Junk"], "a malformed entry is ignored")
	TEST_ASSERT_EQUAL(length(window_dock_wanted("not json")), 0, "junk text docks nothing")
	TEST_ASSERT_EQUAL(length(window_dock_wanted(null)), 0, "an unset layout docks nothing")
	TEST_ASSERT(!("Chat" in window_dock_wanted("{\"Chat\":{\"dock\":false}}")), "a saved float of the chat says nothing: it starts docked")
	TEST_ASSERT(("Vending" in wanted) && !wanted["Vending"], "a floated interface is remembered as floating, not forgotten")
	TEST_ASSERT(!("Junk" in wanted), "a malformed entry says nothing")
	var/list/scrubbed = window_dock_wanted(@'{"col-1":{"dock":true,"group":"g1"},"col-22":{"dock":false,"group":"g2"},"APC":{"dock":true,"group":"g3"}}')
	TEST_ASSERT(!("col-1" in scrubbed) && !("col-22" in scrubbed), "a column window id is not an interface and is never kept")
	TEST_ASSERT(scrubbed["APC"], "a real interface beside them still counts")
	var/datum/window_dock/dock = new(null)
	TEST_ASSERT(dock.wants("StatPanel"), "the stat panel opens docked by default")
	TEST_ASSERT(!dock.wants("Vending"), "an interface with no saved word floats")
	dock.wants_cache = list("Chat" = FALSE)
	TEST_ASSERT(!dock.wants("Chat"), "a chat the player floated stays floating")
	qdel(dock)

/datum/unit_test/dq_window_dock_routing
/datum/unit_test/dq_window_dock_routing/Run()
	TEST_ASSERT(GLOB.window_dock_modal_interfaces["AlertModal"], "alerts stay separate windows")
	TEST_ASSERT(GLOB.window_dock_modal_interfaces["TextInputModal"], "text prompts stay separate windows")
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/obj/item/host = allocate(/obj/item, run_loc_floor_bottom_left)
	var/datum/tgui/dq_dock_probe/ui = new(user, host, "Probe")
	TEST_ASSERT(ui.dockable_interface(), "an ordinary interface may live in the column")
	TEST_ASSERT(!ui.dockable(), "but a UI with no window can neither dock nor float")
	TEST_ASSERT_NULL(ui.dock_window(), "with no client the column has no window for it")
	var/datum/window_dock/dock = new(null)
	TEST_ASSERT(!dock.dock(ui), "an undockable window is refused")
	TEST_ASSERT(!ui.docked, "and stays floating")
	dock.drop_answer(list("wid" = "tgui-window-1", "index" = 0))
	dock.drop_answer(list("wid" = 5))
	TEST_ASSERT(!ui.closing, "a drop answer for a window that is not the client's does nothing")
	TEST_ASSERT(!column_route(null, list("wid" = "statbrowser", "type" = "ready")), "a column message with no client routes nowhere")
	qdel(dock)
	qdel(ui)

/datum/unit_test/dq_window_dock_points
/// A dock with no column to keep: dq_window_dock_column_keeps tests that rule, this one only the float.
/datum/window_dock/dq_may_leave/may_leave(datum/tgui/ui)
	return TRUE

/datum/unit_test/dq_window_dock_points/Run()
	TEST_ASSERT_EQUAL(dock_point_text(list("x" = 120.4, "y" = -30)), "120,-30", "a page point becomes screen text")
	TEST_ASSERT_NULL(dock_point_text(list("x" = "1", "y" = 2)), "a point that is not two numbers is dropped")
	TEST_ASSERT_NULL(dock_point_text("5,5"), "so is anything that is not a point")
	TEST_ASSERT_EQUAL(dock_point_text(list("x" = 120, "y" = 30), list("x" = 330.4, "y" = 700)), "120,30,330,700", "a size the window had in the column rides with the point")
	TEST_ASSERT_EQUAL(dock_point_text(list("x" = 120, "y" = 30), list("x" = 0, "y" = 700)), "120,30", "a size that is not positive is dropped")
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/obj/item/host = allocate(/obj/item, run_loc_floor_bottom_left)
	var/datum/tgui/dq_dock_probe/ui = new(user, host, "Probe")
	var/datum/window_dock/dock = new /datum/window_dock/dq_may_leave(null)
	TEST_ASSERT(!dock.undock(ui, "300,40"), "a floating window has nothing to float out of")
	ui.docked = TRUE
	TEST_ASSERT(dock.undock(ui, "300,40"), "a docked window floats (reopened by its host)")
	TEST_ASSERT(ui.closing, "the column copy closes")
	qdel(dock)
	qdel(ui)

/datum/unit_test/dq_window_dock_view_from_column
/datum/unit_test/dq_window_dock_view_from_column/Run()
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/obj/item/host = allocate(/obj/item, run_loc_floor_bottom_left)
	var/datum/tgui/dq_dock_probe/ui = new(user, host, "Probe")
	ui.dock_message("wm/view", list("hidden" = TRUE))
	TEST_ASSERT(!ui.view_hidden, "a floating window ignores the column's view report")
	ui.docked = TRUE
	ui.dock_message("wm/view", list("hidden" = TRUE))
	TEST_ASSERT(ui.view_hidden, "a collapsed or background docked window stops getting data")
	ui.send_full_update()
	TEST_ASSERT_EQUAL(ui.probe_full, 0, "its updates wait")
	ui.dock_message("wm/view", list("hidden" = FALSE))
	TEST_ASSERT(!ui.view_hidden, "shown again")
	TEST_ASSERT_EQUAL(ui.probe_full, 1, "it gets one fresh update")
	qdel(ui)

/datum/unit_test/dq_stat_panel_raw_messages
/datum/unit_test/dq_stat_panel_raw_messages/Run()
	var/datum/stat_panel_ui/panel = new(null)
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	TEST_ASSERT(!panel.ui_raw_message(user, "Set-Tab", list("tab" = "Status")), "a panel with no client handles nothing")
	TEST_ASSERT(!panel.ui_prepare(user, null), "and opens for no one")
	var/datum/stat_panel_ui/host = new(null)
	TEST_ASSERT(!host.ui_raw_message(null, "Update-Verbs", null), "a message with no user goes nowhere")
	qdel(host)
	qdel(panel)

/// The chat (chat_ui.dm) docks by default, and its messages go to the column page while docked, to its own window while it floats.
/datum/unit_test/dq_chat_window_follows_the_chat
/datum/unit_test/dq_chat_window_follows_the_chat/Run()
	var/datum/window_dock/dock = new(null)
	TEST_ASSERT(dock.wants("Chat"), "the chat opens docked by default")
	dock.wants_cache = list("Chat" = FALSE)
	TEST_ASSERT(!dock.wants("Chat"), "a chat the player floated stays floating")
	qdel(dock)
	var/datum/tgui_window/page = new(null, "dq-chat-page")
	var/datum/tgui_window/column_part/part = new(null, "dq-chat-part")
	var/datum/tgui_window/floating = new(null, "dq-chat-float")
	TEST_ASSERT_EQUAL(chat_window_of(null, page), page, "with no chat window, the chat is the column page's")
	TEST_ASSERT_EQUAL(chat_window_of(part, page), page, "docked, the chat is part of the column page: the page takes its messages")
	TEST_ASSERT_EQUAL(chat_window_of(floating, page), page, "a native window no interface holds (closed, back in the pool) is not the chat's")
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/obj/item/host = allocate(/obj/item, run_loc_floor_bottom_left)
	var/datum/tgui/dq_dock_probe/ui = new(user, host, "Chat")
	rel_set(floating, nameof(/datum/tgui_window::locked_by), ui)
	TEST_ASSERT_EQUAL(chat_window_of(floating, page), floating, "floating, the chat's own window takes its messages")
	rel_clear(floating, nameof(/datum/tgui_window::locked_by))
	qdel(ui)
	qdel(floating)
	qdel(part)
	qdel(page)

/// The chat page's own messages: its draft is kept for the next window, and a chat with no client takes nothing.
/datum/unit_test/dq_chat_ui_raw_messages
/datum/unit_test/dq_chat_ui_raw_messages/Run()
	var/datum/chat_ui/chat = new(null)
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	TEST_ASSERT(!chat.ui_raw_message(user, "chat/draft", list("draft" = "hello")), "a chat with no client handles nothing")
	TEST_ASSERT_EQUAL(chat.draft, "", "and keeps no draft")
	TEST_ASSERT(!chat.ui_prepare(user, null), "and opens for no one")
	TEST_ASSERT_EQUAL(chat.ui_data(null)["draft"], "", "a new window starts from the kept draft")
	TEST_ASSERT(istext(chat.ui_data(null)["session"]) && length(chat.ui_data(null)["session"]), "it names its connection, for the stored log's mark")
	var/datum/chat_ui/other = new(null)
	TEST_ASSERT(other.session != chat.session, "and another connection has another name")
	qdel(other)
	qdel(chat)

/// The stat panel never floats, and the column never gives up its last window (window_dock.dm may_leave()).
/datum/unit_test/dq_window_dock_column_keeps
/datum/unit_test/dq_window_dock_column_keeps/Run()
	var/datum/window_dock/dock = new(null)
	dock.wants_cache = list("StatPanel" = FALSE)
	TEST_ASSERT(dock.wants("StatPanel"), "the stat panel opens docked even when a saved layout floated it")
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/obj/item/host = allocate(/obj/item, run_loc_floor_bottom_left)
	var/datum/tgui/dq_dock_probe/stat = new(user, host, "StatPanel")
	stat.docked = TRUE
	TEST_ASSERT(!dock.may_leave(stat), "the stat panel may not leave the column")
	TEST_ASSERT(!dock.undock(stat), "a float of the stat panel is refused")
	TEST_ASSERT(stat.docked, "and it stays docked")
	var/datum/tgui/dq_dock_probe/pda = new(user, host, "Pda")
	pda.docked = TRUE
	// No other window is docked (the dock counts the client's open column windows; this one has none): the last stays.
	TEST_ASSERT_EQUAL(dock.docked_count(), 0, "a dock with no client counts no docked windows")
	TEST_ASSERT(!dock.may_leave(pda), "the column's last window may not leave it")
	TEST_ASSERT(!dock.undock(pda), "its float is refused")
	var/datum/tgui/dq_dock_probe/floating = new(user, host, "Pda")
	TEST_ASSERT(dock.may_leave(floating), "a window that is not docked is not the column's to keep")
	qdel(floating)
	qdel(pda)
	qdel(stat)
	qdel(dock)

/datum/unit_test/dq_window_dock_never_docked_interfaces
/datum/unit_test/dq_window_dock_never_docked_interfaces/Run()
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/obj/item/host = allocate(/obj/item, run_loc_floor_bottom_left)
	var/datum/tgui/dq_dock_probe/ordinary = new(user, host, "Probe")
	TEST_ASSERT(ordinary.dockable_interface(), "an ordinary interface may dock")
	for(var/interface in GLOB.window_dock_never_docked)
		var/datum/tgui/dq_dock_probe/ui = new(user, host, interface)
		TEST_ASSERT(!ui.dockable_interface(), "[interface] never docks")
		TEST_ASSERT(!ui.dockable(), "[interface] is never offered the dock button or a drop")
	TEST_ASSERT(GLOB.window_dock_never_docked["PreferencesMenu"], "character setup never docks")
	TEST_ASSERT(GLOB.window_dock_never_docked["EscapeMenu"], "the escape menu never docks: it opens centred over the map")

/// A window's saved place and size are the interface's, not the object's: the page keys its stored geometry by `window_key`, and a key per
/// object (its ref) never matched the next object's window, so no size was recalled.
/datum/unit_test/dq_tgui_window_key_is_per_interface
/datum/unit_test/dq_tgui_window_key_is_per_interface/Run()
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/obj/item/first = allocate(/obj/item, run_loc_floor_bottom_left)
	var/obj/item/second = allocate(/obj/item, run_loc_floor_bottom_left)
	var/datum/tgui/dq_dock_probe/one = new(user, first, "Probe")
	var/datum/tgui/dq_dock_probe/two = new(user, second, "Probe")
	var/datum/tgui/dq_dock_probe/other = new(user, first, "Pda")
	TEST_ASSERT(istext(one.window_key) && length(one.window_key), "a window has a key")
	TEST_ASSERT_EQUAL(one.window_key, two.window_key, "two objects' windows of one interface share one saved size")
	TEST_ASSERT(one.window_key != other.window_key, "another interface keeps its own")
	qdel(one)
	qdel(two)
	qdel(other)

/// Every message a window's page sends the dock reaches it: a float drag whose "wm/floated" never arrived left the new window standing
/// where it opened instead of following the pointer, and a drop hint never showed.
/datum/unit_test/dq_window_dock_page_messages_route
/datum/unit_test/dq_window_dock_page_messages_route/Run()
	var/mob/living/carbon/human/user = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/obj/item/host = allocate(/obj/item, run_loc_floor_bottom_left)
	var/datum/tgui/dq_dock_probe/ui = new(user, host, "Probe")
	var/list/expected = list("wm/dock", "wm/float", "wm/floated", "wm/geometry", "wm/dropped", "wm/drophint", "wm/view", "wm/log")
	for(var/type in expected)
		ui.on_message(type, list(), list())
	TEST_ASSERT_EQUAL(length(ui.probe_dock_messages), length(expected), "every dock message of a window's page reaches the dock")
	for(var/type in expected)
		TEST_ASSERT(type in ui.probe_dock_messages, "[type] reaches the dock")
	qdel(ui)
