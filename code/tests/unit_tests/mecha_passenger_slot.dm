// The "Enter Passenger Compartment" search reads each compartment's own slot (OCCUPANT_SLOT_MECHA_PASSENGER), so an occupied compartment is
// skipped and the next free one is boarded.

/datum/unit_test/engine/mecha_passenger_slot

/datum/unit_test/engine/mecha_passenger_slot/run_engine(list/made /*: list(/datum) */)
	var/turf/T = run_loc_floor_bottom_left
	var/obj/mecha/working/ripley/mech = allocate(/obj/mecha/working/ripley, T)
	var/obj/item/mecha_parts/mecha_equipment/tool/passenger/first = allocate(/obj/item/mecha_parts/mecha_equipment/tool/passenger, T)
	var/obj/item/mecha_parts/mecha_equipment/tool/passenger/second = allocate(/obj/item/mecha_parts/mecha_equipment/tool/passenger, T)
	first.attach(mech)
	second.attach(mech)
	first.door_locked = FALSE
	second.door_locked = FALSE
	var/mob/living/carbon/human/rider = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/boarder = allocate(/mob/living/carbon/human, T)
	TEST_ASSERT(move_into(first, OCCUPANT_SLOT_MECHA_PASSENGER, rider), "a passenger takes the first compartment")
	mech.move_inside_passenger(boarder)
	scheduler_advance(5)
	TEST_ASSERT_EQUAL(first.slot_item(OCCUPANT_SLOT_MECHA_PASSENGER), rider, "the occupied compartment keeps its passenger")
	TEST_ASSERT_EQUAL(second.slot_item(OCCUPANT_SLOT_MECHA_PASSENGER), boarder, "the boarder goes to the free compartment, not the occupied one")

// The ledger's slot occupancy count follows move_into() and the release, and a mech's tracked passenger_count (what the remove_passenger
// requirement reads) follows its compartments.
/datum/unit_test/slot_occupancy_count/Run()
	test_driver_begin()
	var/turf/T = run_loc_floor_bottom_left
	var/obj/mecha/working/ripley/mech = allocate(/obj/mecha/working/ripley, T)
	var/obj/item/mecha_parts/mecha_equipment/tool/passenger/seat = allocate(/obj/item/mecha_parts/mecha_equipment/tool/passenger, T)
	seat.attach(mech)
	var/mob/living/carbon/human/rider = allocate(/mob/living/carbon/human, T)
	TEST_ASSERT_EQUAL(seat.slot_occupancy(OCCUPANT_SLOT_MECHA_PASSENGER), 0, "an empty compartment counts 0")
	TEST_ASSERT_EQUAL(mech.passenger_count, 0, "and the mech tracks no passengers")
	TEST_ASSERT_NOTNULL(mech.has_passengers(null), "so the no-passengers requirement refuses")
	TEST_ASSERT(move_into(seat, OCCUPANT_SLOT_MECHA_PASSENGER, rider), "a passenger takes the compartment")
	TEST_ASSERT_EQUAL(seat.slot_occupancy(OCCUPANT_SLOT_MECHA_PASSENGER), 1, "move_into writes the count")
	TEST_ASSERT_EQUAL(mech.passenger_count, 1, "the mech's tracked count follows")
	TEST_ASSERT_NULL(mech.has_passengers(null), "and the requirement allows")
	rider.forceMove(T)
	TEST_ASSERT_EQUAL(seat.slot_occupancy(OCCUPANT_SLOT_MECHA_PASSENGER), 0, "the release writes it back")
	TEST_ASSERT_EQUAL(mech.passenger_count, 0, "and the mech's count follows the release")

/mob/living/carbon/proc/leave_passenger_listed() as num
	for(var/list/row as anything in op_menu(src, src, null))
		if(row["key"] == "leave_passenger")
			return TRUE
	return FALSE

/// The passenger's Eject menu entry is listed on them while they are inside a compartment and gone once they are out; using it gets them out of an unlocked one.
/datum/unit_test/mecha_passenger_eject_verb

/datum/unit_test/mecha_passenger_eject_verb/Run()
	var/turf/T = test_floor()
	var/obj/item/mecha_parts/mecha_equipment/tool/passenger/seat = allocate(/obj/item/mecha_parts/mecha_equipment/tool/passenger, T)
	var/mob/living/carbon/human/rider = allocate(/mob/living/carbon/human, T)
	TEST_ASSERT(!rider.leave_passenger_listed(), "nobody has the Eject entry before boarding")
	TEST_ASSERT(move_into(seat, OCCUPANT_SLOT_MECHA_PASSENGER, rider), "the passenger takes the compartment")
	TEST_ASSERT(rider.leave_passenger_listed(), "boarding lists the Eject entry")
	seat.door_locked = FALSE
	rider.leave_passenger_compartment()
	TEST_ASSERT_NULL(seat.slot_item(OCCUPANT_SLOT_MECHA_PASSENGER), "the verb gets the passenger out of an unlocked compartment")
	TEST_ASSERT(!rider.leave_passenger_listed(), "leaving removes the Eject entry")
	TEST_ASSERT(!(/mob/living/carbon/proc/leave_passenger_compartment in rider.verbs), "and it is never a verb")

/// The sleeper's slow release: the pilot starts it from the exosuit's menu, the occupant starts it by resisting. (The minute itself is the framework's
/// after(); the test runs the completion directly, since a minute of test clock also ticks the humans' life through an unrelated atmospherics bind.)
/datum/unit_test/mecha_sleeper_release_sequence

/datum/unit_test/mecha_sleeper_release_sequence/Run()
	test_driver_begin()
	var/turf/T = test_floor()
	var/obj/mecha/working/ripley/mech = allocate(/obj/mecha/working/ripley, T)
	var/obj/item/mecha_parts/mecha_equipment/tool/sleeper/sleeper = allocate(/obj/item/mecha_parts/mecha_equipment/tool/sleeper, T)
	sleeper.attach(mech)
	var/mob/living/carbon/human/pilot = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/patient = allocate(/mob/living/carbon/human, T)
	TEST_ASSERT(move_into(mech, MECHA_SLOT_PILOT, pilot), "the pilot takes the seat")
	var/datum/op_result/empty = test_menu(pilot, mech, "mecha_sleeper_release")
	TEST_ASSERT_EQUAL(empty?.outcome, ACT_REFUSED, "with nobody in the sleeper the entry is refused")
	TEST_ASSERT(move_into(sleeper, OCCUPANT_SLOT_MECHA_SLEEPER, patient), "the patient takes the sleeper")
	var/datum/op_result/started = test_menu(pilot, mech, "mecha_sleeper_release")
	TEST_ASSERT(test_op_committed(started), "the pilot starts the release")
	TEST_ASSERT_EQUAL(sleeper.slot_item(OCCUPANT_SLOT_MECHA_SLEEPER), patient, "the patient is still inside right after it starts")
	sleeper.release_sequence_done(patient)
	TEST_ASSERT_NULL(sleeper.slot_item(OCCUPANT_SLOT_MECHA_SLEEPER), "when the release completes, the patient is out")
	TEST_ASSERT(move_into(sleeper, OCCUPANT_SLOT_MECHA_SLEEPER, patient), "the patient takes the sleeper again")
	sleeper.container_resist(patient)
	TEST_ASSERT_EQUAL(sleeper.slot_item(OCCUPANT_SLOT_MECHA_SLEEPER), patient, "resisting starts the sequence and does not free the patient at once")
