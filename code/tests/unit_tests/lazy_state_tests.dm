// Lazy owned state (owns_one(lazy = TRUE), code/engine/declare/lazy_state.dm): rarely used state is a small datum the holder owns, made on its first write.

/// The state datum: one tracked number a draw reads.
/datum/burn_tracker_state
	var/fuel = 0
	var/limit = 7

/// A drawn fixture holding the state lazily.
/obj/fixture_lazy_lamp
	icon = 'icons/obj/lighting.dmi'
	icon_state = "lamp0"
	var/datum/burn_tracker_state/burn_tracker

CAPABILITIES(/obj/fixture_lazy_lamp)
	owns_one(nameof(burn_tracker), /datum/burn_tracker_state, lazy = TRUE)

/obj/fixture_lazy_lamp/draw(datum/look/look)
	..()
	look.state(STATE_GET(src, burn_tracker, fuel) > 0 ? "lamp1" : "lamp0")

/// A read allocates nothing; the first write makes the datum once, owned by the holder; later writes reuse it.
/datum/unit_test/lazy_state_made_on_first_write

/datum/unit_test/lazy_state_made_on_first_write/Run()
	var/obj/fixture_lazy_lamp/L = allocate(/obj/fixture_lazy_lamp, test_floor())
	var/made = GLOB.lazy_states_made
	TEST_ASSERT_NULL(L.burn_tracker, "a fresh holder has no state datum")
	TEST_ASSERT_EQUAL(L.burn_tracker?.fuel, null, "a read of an unmade state is null")
	TEST_ASSERT_EQUAL(GLOB.lazy_states_made, made, "a read made nothing")
	var/datum/burn_tracker_state/S = burn_tracker_of(L)
	TEST_ASSERT_NOTNULL(S, "burn_tracker_of() makes the state")
	TEST_ASSERT_EQUAL(L.burn_tracker, S, "the holder's var names it")
	TEST_ASSERT_EQUAL(owner_of(S), L, "the holder owns it")
	TEST_ASSERT_EQUAL(burn_tracker_of(L), S, "a second call returns the same datum")
	TEST_ASSERT_EQUAL(GLOB.lazy_states_made, made + 1, "one datum was made in all")

/// The state dies with its holder: nothing collects it.
/datum/unit_test/lazy_state_dies_with_holder

/datum/unit_test/lazy_state_dies_with_holder/Run()
	var/obj/fixture_lazy_lamp/L = new(test_floor())
	var/datum/burn_tracker_state/S = burn_tracker_of(L)
	qdel(L)
	TEST_ASSERT(QDELETED(S), "the owned state is deleted with its holder")

/// A write to the state's var is observable: a draw reading `burn_tracker?.fuel` redraws; an unchanged write does not.
/datum/unit_test/lazy_state_write_redraws

/datum/unit_test/lazy_state_write_redraws/Run()
	var/obj/fixture_lazy_lamp/L = allocate(/obj/fixture_lazy_lamp, test_floor())
	refresh_flush()
	TEST_ASSERT_EQUAL(L.icon_state, "lamp0", "the lamp starts dark")
	burn_tracker_of(L) // makes the state; the make itself is not the write under test
	refresh_flush()
	var/published = GLOB.lazy_state_published
	burn_tracker_of(L).set_fuel(5)
	TEST_ASSERT_EQUAL(GLOB.lazy_state_published, published + 1, "the write was published on the holder")
	TEST_ASSERT(L.refresh_queued & DEP_DRAW, "a write the draw reads queues the redraw (queued: [L.refresh_queued])")
	refresh_flush()
	TEST_ASSERT_EQUAL(L.icon_state, "lamp1", "the draw followed the write")
	burn_tracker_of(L).set_fuel(5)
	TEST_ASSERT(!(L.refresh_queued & DEP_DRAW), "writing the same value queues nothing")
	burn_tracker_of(L).set_fuel(0)
	refresh_flush()
	TEST_ASSERT_EQUAL(L.icon_state, "lamp0", "writing it back redraws the dark lamp")

/// A write during the holder's teardown still returns something to write to, and keeps nothing.
/datum/unit_test/lazy_state_during_teardown

/datum/unit_test/lazy_state_during_teardown/Run()
	var/obj/fixture_lazy_lamp/L = new(test_floor())
	qdel(L)
	var/datum/burn_tracker_state/S = burn_tracker_of(L)
	TEST_ASSERT_NOTNULL(S, "an accessor on a deleted holder still answers")
	TEST_ASSERT_NULL(owner_of(S), "and what it answers belongs to nobody")
	TEST_ASSERT_NULL(L.burn_tracker, "the deleted holder keeps nothing")

/// STATE_GET reads the field, or the state type's own default while the holder has no state, and allocates nothing.
/datum/unit_test/lazy_state_get_reads_default

/datum/unit_test/lazy_state_get_reads_default/Run()
	var/obj/fixture_lazy_lamp/L = allocate(/obj/fixture_lazy_lamp, test_floor())
	var/made = GLOB.lazy_states_made
	TEST_ASSERT_EQUAL(STATE_GET(L, burn_tracker, limit), 7, "no state: the type's default")
	TEST_ASSERT_EQUAL(STATE_GET(L, burn_tracker, fuel), 0, "no state: a zero default")
	TEST_ASSERT_EQUAL(GLOB.lazy_states_made, made, "reads made nothing")
	burn_tracker_of(L).set_limit(3)
	TEST_ASSERT_EQUAL(STATE_GET(L, burn_tracker, limit), 3, "state: the field")
	TEST_ASSERT_EQUAL(STATE_GET(L, burn_tracker, fuel), 0, "state: an untouched field keeps its default")
	burn_tracker_of(L).set_limit(7)
	TEST_ASSERT_NOTNULL(L.burn_tracker, "a write back to the default frees nothing")

/// x_clear() ends the feature: the datum goes and the var reads null (defaults again); a later write makes a new one.
/datum/unit_test/lazy_state_clear

/datum/unit_test/lazy_state_clear/Run()
	var/obj/fixture_lazy_lamp/L = allocate(/obj/fixture_lazy_lamp, test_floor())
	var/datum/burn_tracker_state/S = burn_tracker_of(L)
	S.set_limit(1)
	burn_tracker_clear(L)
	TEST_ASSERT_NULL(L.burn_tracker, "the var is null again")
	TEST_ASSERT(QDELETED(S), "the cleared state is deleted")
	TEST_ASSERT_EQUAL(STATE_GET(L, burn_tracker, limit), 7, "defaults again")
	burn_tracker_clear(L) // clearing nothing is fine
	TEST_ASSERT(burn_tracker_of(L) != S, "a later write makes a new datum")

/// The var form: STATE_SET makes nothing for a default value, makes the state for another, and drops it when every field is default again.
/datum/unit_test/lazy_state_set_default_rules

/datum/unit_test/lazy_state_set_default_rules/Run()
	var/obj/fixture_lazy_lamp/L = allocate(/obj/fixture_lazy_lamp, test_floor())
	STATE_SET(L, burn_tracker, limit, 7)
	TEST_ASSERT_NULL(L.burn_tracker, "a default write with no state makes none")
	STATE_SET(L, burn_tracker, limit, 3)
	TEST_ASSERT_NOTNULL(L.burn_tracker, "a non-default write makes the state")
	STATE_SET(L, burn_tracker, fuel, 2)
	STATE_SET(L, burn_tracker, limit, 7)
	TEST_ASSERT_NOTNULL(L.burn_tracker, "a field still off its default keeps the state")
	STATE_SET(L, burn_tracker, fuel, 0)
	TEST_ASSERT_NULL(L.burn_tracker, "the state goes when every field is default again")

/// A table-form holder carries no var: its states are rows keyed by its slot, found by peek, dropped when it is destroyed.
/obj/fixture_lazy_table_probe

CAPABILITIES(/obj/fixture_lazy_table_probe)
	lazy_state(tab_slot, /datum/tab_slot_state)

/datum/tab_slot_state
	parent_type = /datum/lazy_state
	/// The probe row's fields (a doc line here: DreamMaker joins the line after a bare `lazy_state` macro name into it).
	var/amount = 4
	var/tag_text //: text|null

/datum/unit_test/lazy_state_table_form

/datum/unit_test/lazy_state_table_form/Run()
	var/obj/fixture_lazy_table_probe/P = new(test_floor())
	// A fresh atom may already have a slot: the refresh queue keys its first draw by slot (refresh_queue_push()). What the table form must not do is
	// give the holder one: a read and a default write leave its slot as it was.
	var/slot_at_birth = P.handle_slot
	TEST_ASSERT_EQUAL(STATE_PEEK(P, tab_slot, amount), 4, "no row: the type's default")
	TEST_ASSERT_EQUAL(P.handle_slot, slot_at_birth, "a read gives the holder no slot")
	STATE_SET(P, tab_slot, amount, 4)
	TEST_ASSERT_NULL(tab_slot_peek(P), "a default write with no row makes none")
	TEST_ASSERT_EQUAL(P.handle_slot, slot_at_birth, "nor does a default write")
	STATE_SET(P, tab_slot, amount, 9)
	var/datum/tab_slot_state/S = tab_slot_peek(P)
	TEST_ASSERT_NOTNULL(S, "a non-default write makes the row")
	TEST_ASSERT_EQUAL(STATE_PEEK(P, tab_slot, amount), 9, "and reads back")
	TEST_ASSERT_EQUAL(S.lazy_holder_slot, P.handle_slot, "the row names its holder's slot")
	STATE_SET(P, tab_slot, amount, 4)
	TEST_ASSERT_NULL(tab_slot_peek(P), "the row goes when every field is default again")
	var/datum/tab_slot_state/T = tab_slot_of(P)
	T.set_tag_text("x")
	qdel(P)
	TEST_ASSERT_NULL(GLOB.lazy_state_tables["tab_slot"]?[T.lazy_holder_slot], "a destroyed holder leaves no row in the table")
/// A movable that holds live movement state (a lazy runtime field off its default) cannot be serialized; one at defaults can.
/datum/unit_test/lazy_state_movable_refusal

/datum/unit_test/lazy_state_movable_refusal/Run()
	var/obj/item/pen/pen = allocate(/obj/item/pen, test_floor())
	TEST_ASSERT_NULL(pen.state_refusal(), "a plain pen serializes")
	STATE_SET(pen, movable_misc, belly_cycles, 3)
	TEST_ASSERT_NOTNULL(pen.state_refusal(), "a pen with a live belly counter is refused")
	STATE_SET(pen, movable_misc, belly_cycles, 0)
	TEST_ASSERT_NULL(pen.state_refusal(), "and serializes again once it is back at its default")

