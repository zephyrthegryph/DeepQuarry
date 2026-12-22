// A double click does not also do the single click's work (code/engine/kernel/inbox.dm, SSinput.hold_click()): BYOND sends the first press of a double
// click as a Click and the second as a DblClick, so a plain click on an atom that declares a double_click_on() entry is held for
// INPUT_DOUBLE_CLICK_WINDOW. A DblClick on the same target drops it; otherwise it runs as a single click when the window ends. Every test drives
// BYOND's own callbacks (atom/Click, atom/DblClick through with_actor(), as a client's input arrives) on the kernel test clock, with the fixtures of
// input_one_path_tests.dm: a probe that declares click_on() and double_click_on(), and a plain structure that declares neither.

/datum/unit_test/double_click_hold
	abstract_type = /datum/unit_test/double_click_hold

/datum/unit_test/double_click_hold/proc/rows_of(list/seen, what as text) as num
	. = 0
	for(var/list/row as anything in seen)
		if(row[1] == what)
			.++

/// A single click on an atom that declares a double click waits out the window, then runs once, as a single click.
/datum/unit_test/double_click_hold/single_after_window

/datum/unit_test/double_click_hold/single_after_window/Run()
	test_driver_begin()
	input_force_room(TRUE)
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/fixture_one_path_actor/user = allocate(/mob/living/carbon/human/fixture_one_path_actor, T)
	var/obj/structure/fixture_one_path_probe/probe = allocate(/obj/structure/fixture_one_path_probe, T)

	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(probe, T, "mapwindow.map", "icon-x=16;icon-y=16;left=1;button=left"))
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 0, "the click is held while a double click may follow")
	TEST_ASSERT_EQUAL(length(SSinput.waiting(user)), 1, "the clicker's inbox holds it")
	test_time(INPUT_DOUBLE_CLICK_WINDOW - 1)
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 0, "it is still held just before the window ends")
	test_time(2)
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 1, "when the window ends it runs once, as a single click")
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "double"), 0, "and nothing double-clicked")
	TEST_ASSERT_EQUAL(length(SSinput.waiting(user)), 0, "nothing is held any more")
	test_time(INPUT_DOUBLE_CLICK_WINDOW * 2)
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 1, "and it never runs again")
	input_force_room(null)
	test_driver_end()

/// A double click (Click, the second press and release, DblClick) runs only the double_click_on() entry: the held click is dropped.
/datum/unit_test/double_click_hold/double_runs_only_double

/datum/unit_test/double_click_hold/double_runs_only_double/Run()
	test_driver_begin()
	input_force_room(TRUE)
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/fixture_one_path_actor/user = allocate(/mob/living/carbon/human/fixture_one_path_actor, T)
	var/obj/structure/fixture_one_path_probe/probe = allocate(/obj/structure/fixture_one_path_probe, T)

	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(probe, T, "mapwindow.map", "left=1"))
	test_time(2)
	// The second press and its release come between the Click and the DblClick: they must not release the held click.
	input_submit(new /datum/input_event/click/client_mouse(user, INPUT_MOUSE_DOWN, probe, null, T, "mapwindow.map", "left=1"))
	input_submit(new /datum/input_event/click/client_mouse(user, INPUT_MOUSE_UP, probe, null, T, "mapwindow.map", "left=1"))
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 0, "the second press does not release the held click")
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_DblClick), list(probe, T, "mapwindow.map", "left=1"))
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "double"), 1, "the double click runs double_click_on() once")
	TEST_ASSERT_EQUAL(length(SSinput.waiting(user)), 0, "and the held click is gone from the inbox")
	test_time(INPUT_DOUBLE_CLICK_WINDOW * 2)
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 0, "and the single click never runs")
	TEST_ASSERT_EQUAL(rows_of(user.path_seen, "default_click"), 0, "nor the default click handling")
	TEST_ASSERT_EQUAL(rows_of(user.path_seen, "default_double"), 0, "nor the default double click")
	input_force_room(null)
	test_driver_end()

/// A double click the entry declines (INPUT_FALLTHROUGH) was a click after all: the held click runs, once, before the default double click.
/datum/unit_test/double_click_hold/declined_double_runs_click

/datum/unit_test/double_click_hold/declined_double_runs_click/Run()
	test_driver_begin()
	input_force_room(TRUE)
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/fixture_one_path_actor/user = allocate(/mob/living/carbon/human/fixture_one_path_actor, T)
	var/obj/structure/fixture_one_path_probe/declining/probe = allocate(/obj/structure/fixture_one_path_probe/declining, T)

	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(probe, T, "mapwindow.map", "left=1"))
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 0, "the click is held")
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_DblClick), list(probe, T, "mapwindow.map", "left=1"))
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "double"), 1, "the double click reaches the declining entry")
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 1, "which gives the held click back: it runs once")
	TEST_ASSERT_EQUAL(rows_of(user.path_seen, "default_double"), 1, "then the default double click")
	test_time(INPUT_DOUBLE_CLICK_WINDOW * 2)
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 1, "and the click never runs a second time")
	input_force_room(null)
	test_driver_end()

/// Clicks that are not held: an atom with no double click resolves at once, and so does a modifier click (examine, pull, point) on one that has one.
/// A click on another atom runs a held click first, in order.
/datum/unit_test/double_click_hold/unheld_clicks_resolve_at_once

/datum/unit_test/double_click_hold/unheld_clicks_resolve_at_once/Run()
	test_driver_begin()
	input_force_room(TRUE)
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/fixture_one_path_actor/user = allocate(/mob/living/carbon/human/fixture_one_path_actor, T)
	var/obj/structure/fixture_one_path_probe/probe = allocate(/obj/structure/fixture_one_path_probe, T)
	var/obj/structure/fixture_one_path_plain/plain = allocate(/obj/structure/fixture_one_path_plain, T)

	TEST_ASSERT(!input_click_waits_for_double(plain, "left=1"), "a type with no double_click_on() is not held")
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(plain, T, "mapwindow.map", "left=1"))
	TEST_ASSERT_EQUAL(rows_of(user.path_seen, "default_click"), 1, "a click on it resolves at once, with no time passing")
	TEST_ASSERT_EQUAL(length(SSinput.waiting(user)), 0, "and nothing is held")

	for(var/mods in list("left=1;shift=1", "left=1;ctrl=1", "left=1;alt=1", "middle=1", "middle=1;shift=1", "right=1"))
		TEST_ASSERT(!input_click_waits_for_double(probe, mods), "a [mods] click is not held")
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(probe, T, "mapwindow.map", "left=1;shift=1"))
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 1, "a shift-click on an atom that declares a double click resolves at once")
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(probe, T, "mapwindow.map", "left=1;ctrl=1"))
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 2, "and so does a ctrl-click")
	TEST_ASSERT_EQUAL(length(SSinput.waiting(user)), 0, "nothing was held")

	// A held click, then a click on something else before its window ends: the held one runs first, then the new one, both at once.
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(probe, T, "mapwindow.map", "left=1"))
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 2, "a plain click on the probe is held")
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(plain, T, "mapwindow.map", "left=1"))
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 3, "a click elsewhere runs the held click first")
	TEST_ASSERT_EQUAL(rows_of(user.path_seen, "default_click"), 2, "and then itself")
	test_time(INPUT_DOUBLE_CLICK_WINDOW * 2)
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 3, "the held click ran once only")
	input_force_room(null)
	test_driver_end()

/// A type that answers click_on() and double_click_on() with one handler counts the second press as one more click: nothing to tell apart, nothing held.
/obj/structure/fixture_one_path_probe/same_handler

CAPABILITIES(/obj/structure/fixture_one_path_probe/same_handler)
	click_on(PROC_REF(probe_click))
	double_click_on(PROC_REF(probe_click))

/datum/unit_test/double_click_hold/same_handler_not_held

/datum/unit_test/double_click_hold/same_handler_not_held/Run()
	var/turf/T = containment_floor()
	var/obj/structure/fixture_one_path_probe/same_handler/probe = allocate(/obj/structure/fixture_one_path_probe/same_handler, T)
	TEST_ASSERT(!input_click_waits_for_double(probe, "left=1"), "a double click that is the click handler again does not hold the click")
	var/obj/structure/fixture_one_path_probe/other = allocate(/obj/structure/fixture_one_path_probe, T)
	TEST_ASSERT(input_click_waits_for_double(other, "left=1"), "a double click of its own does")

/// A real client sends one double click as Click, DblClick, Click: the release of the second press reaches the server as one more Click, about 0.1 s
/// after the DblClick (the test server's input log). That Click is part of the double click: it is dropped, not held and run as a single click. Only
/// that one is: the next click is a click again.
/datum/unit_test/double_click_hold/trailing_click_dropped

/datum/unit_test/double_click_hold/trailing_click_dropped/Run()
	test_driver_begin()
	input_force_room(TRUE)
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/fixture_one_path_actor/user = allocate(/mob/living/carbon/human/fixture_one_path_actor, T)
	var/obj/structure/fixture_one_path_probe/probe = allocate(/obj/structure/fixture_one_path_probe, T)
	var/dropped = SSinput.double_tails_dropped

	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(probe, T, "mapwindow.map", "left=1"))
	test_time(2)
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_DblClick), list(probe, T, "mapwindow.map", "left=1"))
	test_time(1)
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(probe, T, "mapwindow.map", "left=1"))
	TEST_ASSERT_EQUAL(SSinput.double_tails_dropped - dropped, 1, "the Click after the DblClick is dropped as the double click's own")
	TEST_ASSERT_EQUAL(length(SSinput.waiting(user)), 0, "it is not held")
	test_time(INPUT_DOUBLE_CLICK_WINDOW * 2)
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "double"), 1, "the double click ran once")
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 0, "and no single click ran, for either press")

	// The next click is a click: held, then run once.
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(probe, T, "mapwindow.map", "left=1"))
	TEST_ASSERT_EQUAL(length(SSinput.waiting(user)), 1, "a later click is held again")
	test_time(INPUT_DOUBLE_CLICK_WINDOW * 2)
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 1, "and runs as a single click")
	TEST_ASSERT_EQUAL(SSinput.double_tails_dropped - dropped, 1, "nothing else was dropped")
	input_force_room(null)
	test_driver_end()

/// The window is 0.3 s: a click waits that long for a double click (every single click on a bag is delayed by it), a DblClick that arrives just inside it
/// still drops the held click, and the trailing Click of the second release (about 0.1 s after the DblClick) is dropped well within the same window.
/datum/unit_test/double_click_hold/window_is_three_tenths

/datum/unit_test/double_click_hold/window_is_three_tenths/Run()
	TEST_ASSERT_EQUAL(INPUT_DOUBLE_CLICK_WINDOW, 3, "the window is 0.3 s (3 ds)")
	test_driver_begin()
	input_force_room(TRUE)
	var/turf/T = containment_floor()
	var/mob/living/carbon/human/fixture_one_path_actor/user = allocate(/mob/living/carbon/human/fixture_one_path_actor, T)
	var/obj/structure/fixture_one_path_probe/probe = allocate(/obj/structure/fixture_one_path_probe, T)
	var/dropped = SSinput.double_tails_dropped

	// A single click runs when 0.3 s have passed, not before.
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(probe, T, "mapwindow.map", "left=1"))
	test_time(INPUT_DOUBLE_CLICK_WINDOW - 1)
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 0, "still held 0.2 s after the click")
	test_time(2)
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 1, "run as a single click once 0.3 s passed")

	// A DblClick just inside the window cancels the held click; its trailing Click 0.2 s later is dropped.
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(probe, T, "mapwindow.map", "left=1"))
	test_time(INPUT_DOUBLE_CLICK_WINDOW - 1)
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_DblClick), list(probe, T, "mapwindow.map", "left=1"))
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "double"), 1, "the double click ran")
	TEST_ASSERT_EQUAL(length(SSinput.waiting(user)), 0, "and took the held click out of the inbox")
	test_time(2)
	with_actor(user, GLOBAL_PROC, GLOBAL_PROC_REF(test_input_Click), list(probe, T, "mapwindow.map", "left=1"))
	TEST_ASSERT_EQUAL(SSinput.double_tails_dropped - dropped, 1, "the trailing Click 0.2 s after the DblClick is dropped")
	test_time(INPUT_DOUBLE_CLICK_WINDOW * 2)
	TEST_ASSERT_EQUAL(rows_of(probe.path_seen, "click"), 1, "no other single click ran")
	input_force_room(null)
	test_driver_end()
