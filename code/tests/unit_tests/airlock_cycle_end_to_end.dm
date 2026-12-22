// A mapped space-facing airlock cycled the way a player does it, on the real map (--full-map): the player stands in the chamber and presses
// "cycle_ext" on the controller's window; the chamber pumps down and the outer door opens, twice over. When each player starts suffocating
// is logged (information only: breathing's timing is tested in its own lane). The test waits on the wall clock: the injected test clock never runs the live
// items the map's controllers, vents and the player's Life armed at boot (doc/testing.md "The kernel clock").

/// Time a cycle may take before the test gives up on it.
#define CYCLE_E2E_LIMIT (150 SECONDS)
/// Chamber pressure (kPa) below which the air is unbreathable: oxygen far under the 16 kPa a human needs.
#define CYCLE_E2E_UNBREATHABLE_KPA 20

/// The mapped vent an airlock pumps the chamber with.
/proc/cycle_e2e_vent(obj/machinery/embedded_controller/radio/airlock/P) as /obj/machinery/atmospherics/unary/vent_pump
	for(var/obj/machinery/atmospherics/unary/vent_pump/V in world)
		if(V.id_tag && V.id_tag == P.tag_airpump)
			return V

/// One line of what the cycle is doing: the airlock's state, the chamber and the vent pumping it.
/proc/cycle_e2e_trace(obj/machinery/embedded_controller/radio/airlock/P, turf/chamber) as text
	var/obj/machinery/atmospherics/unary/vent_pump/V = cycle_e2e_vent(P)
	var/obj/machinery/embedded_controller/C = P
	. = "state [P.cycle_state] -> [P.target_state], chamber region [round(P.chamber_pressure(), 0.1)] kPa target [round(P.target_pressure, 0.1)] \
		pumps [P.pumps_running() ? "on" : "off"] purge [P.purge] watches [length(P.chamber_watches)]; sensor tile air [round(chamber?.return_air()?.return_pressure(), 0.1)] kPa; controller step [C?.processing_shown ? "on" : "off"] work [work_started(C) ? "started" : "stopped"]"
	if(V)
		. += "; vent [V.id_tag] power [V.use_power] direction [V.pump_direction] checks [V.get_pressure_checks()] external [V.get_external_pressure_bound()] internal [V.get_internal_pressure_bound()] operable [V.operable()] pipe [round(V.air_contents?.return_pressure(), 0.1)] kPa"
	else
		. += "; no vent tagged [P.tag_airpump]"

/datum/unit_test/airlock_cycle_end_to_end
	timeout = 300
	/// The player in the chamber.
	var/mob/living/carbon/human/player

/// The mapped space-facing airlocks: a plain cycling airlock controller whose chamber holds air and whose outside reads vacuum.
/datum/unit_test/airlock_cycle_end_to_end/proc/space_airlocks() as /list
	. = list()
	for(var/obj/machinery/embedded_controller/radio/airlock/C in world)
		if(istype(C, /obj/machinery/embedded_controller/radio/airlock/docking_port) || istype(C, /obj/machinery/embedded_controller/radio/airlock/docking_port_multi))
			continue
		var/obj/machinery/embedded_controller/radio/airlock/P = C
		if(!istype(P) || !C.operable())
			continue
		if(P.external_pressure() > 5 || P.chamber_pressure() < 80)
			continue
		if(!cycle_e2e_vent(P) || !cycle_e2e_door(P.tag_exterior_door) || !cycle_e2e_chamber(P))
			continue
		. += C

/// The mapped door tagged `tag`.
/datum/unit_test/airlock_cycle_end_to_end/proc/cycle_e2e_door(tag) as /obj/machinery/door/airlock
	for(var/obj/machinery/door/airlock/D in world)
		if(D.id_tag && D.id_tag == tag)
			return D

/// The chamber floor: the turf of the airlock's chamber sensor.
/datum/unit_test/airlock_cycle_end_to_end/proc/cycle_e2e_chamber(obj/machinery/embedded_controller/radio/airlock/P) as /turf
	for(var/obj/machinery/airlock_sensor/S in world)
		if(S.id_tag == P.tag_chamber_sensor)
			return get_turf(S)

/datum/unit_test/airlock_cycle_end_to_end/Run()
	capture_ambient() // before any time passes
	if(baseline?["solids"])
		defer_cleanup(null, GLOBAL_PROC_REF(unit_test_solid_restore), baseline["solids"])
	// The rooms' air alarms switch their vents on and off as minutes of world time drift the rooms (the telecomms rooms cool by themselves): put them back.
	for(var/obj/machinery/atmospherics/unary/vent_pump/V in world)
		defer_cleanup(V, TYPE_PROC_REF(/obj/machinery/atmospherics/unary/vent_pump, set_use_power), V.use_power)
	var/list/airlocks = space_airlocks()
	log_test("[length(airlocks)] space-facing mapped airlocks")
	if(!length(airlocks))
		log_test("this map has no space-facing airlock controller")
		return
	// Every one at once, a player in each chamber: one cycle is half a minute of world time.
	var/list/players = list()
	for(var/obj/machinery/embedded_controller/radio/airlock/C as anything in airlocks)
		var/obj/machinery/embedded_controller/radio/airlock/P = C
		var/turf/chamber = cycle_e2e_chamber(P)
		for(var/turf/open/T in range(2, chamber))
			atmos_test_snapshot_air_around(T) // the chamber, its doors' turfs and what the vented gas spreads to: put back when the test ends
		var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, chamber)
		var/obj/item/card/id/I = allocate(/obj/item/card/id, chamber)
		I.set_access(SSaccess.get_all_accesses())
		H.equip_to_slot_or_del(I, SLOT_ID_ID)
		players[C] = H
		var/list/others = list()
		for(var/obj/machinery/atmospherics/unary/U in range(2, chamber))
			var/obj/machinery/atmospherics/unary/vent_pump/V = U
			if(istype(V) && V.id_tag == P.tag_airpump)
				continue
			others += "[U.type] [("id_tag" in U.vars) ? U.vars["id_tag"] : ""] at [U.x],[U.y] power [U.use_power][istype(V) ? " direction [V.pump_direction] external [V.get_external_pressure_bound()] checks [V.get_pressure_checks()]" : ""]"
		log_test("[P.id_tag] chamber [chamber.x],[chamber.y],[chamber.z] ([get_area(chamber)]): other atmos devices near it: [length(others) ? jointext(others, "; ") : "none"]")
	cycle_out(airlocks, players, 1)
	cycle_in(airlocks, players)

/// Every airlock cycled to the outside at once, its player in the chamber; asserts the outer doors open.
/datum/unit_test/airlock_cycle_end_to_end/proc/cycle_out(list/airlocks, list/players, round as num) as null
	var/list/unbreathable_at = list()
	var/list/suffocating_at = list()
	var/list/opened_at = list()
	// The players breathe freely again before the round (the last round's oxygen alert is gone), or the logged timing would read the old alert.
	for(var/i in 1 to 30)
		var/gasping = 0
		for(var/C in players)
			var/mob/living/carbon/human/H = players[C]
			if(H.alerts?["oxy"])
				gasping++
		if(!gasping)
			break
		sleep(1 SECOND)
	for(var/obj/machinery/embedded_controller/radio/airlock/C as anything in airlocks)
		var/obj/machinery/embedded_controller/radio/airlock/P = C
		var/mob/living/carbon/human/H = players[C]
		H.forceMove(cycle_e2e_chamber(P))
		hc_ui(H, C, "cycle_ext")
	var/list/last_kpa = list()
	var/waited = 0
	while(waited < CYCLE_E2E_LIMIT && length(opened_at) < length(airlocks))
		sleep(1 SECOND)
		waited += 1 SECOND
		for(var/obj/machinery/embedded_controller/radio/airlock/C as anything in airlocks)
			var/obj/machinery/embedded_controller/radio/airlock/P = C
			var/turf/chamber = cycle_e2e_chamber(P)
			var/mob/living/carbon/human/H = players[C]
			var/kpa = chamber.return_air()?.return_pressure()
			if(!isnull(last_kpa[C]) && kpa - last_kpa[C] > 0.5 && P.cycle_state == 2)
				log_test("RISE [waited / (1 SECOND)] s [P.id_tag]: [round(last_kpa[C], 0.1)] -> [round(kpa, 0.1)] kPa while depressurizing; [cycle_e2e_trace(P, chamber)]")
			last_kpa[C] = kpa
			if(isnull(unbreathable_at[C]) && kpa < CYCLE_E2E_UNBREATHABLE_KPA)
				unbreathable_at[C] = waited
			if(isnull(suffocating_at[C]) && H.alerts?["oxy"])
				suffocating_at[C] = waited
			if(isnull(opened_at[C]) && !cycle_e2e_door(P.tag_exterior_door).density)
				opened_at[C] = waited
		if(waited % (10 SECONDS) == 0)
			for(var/obj/machinery/embedded_controller/radio/airlock/C as anything in airlocks)
				if(isnull(opened_at[C]))
					var/obj/machinery/embedded_controller/radio/airlock/P = C
					log_test("[waited / (1 SECOND)] s [P.id_tag]: [cycle_e2e_trace(P, cycle_e2e_chamber(P))]")
	var/list/stuck = list()
	var/list/late_breath = list()
	for(var/obj/machinery/embedded_controller/radio/airlock/C as anything in airlocks)
		var/obj/machinery/embedded_controller/radio/airlock/P = C
		var/u = unbreathable_at[C]
		var/s = suffocating_at[C]
		log_test("round [round] [P.id_tag] ([C.type]) at [C.x],[C.y],[C.z]: outer door [isnull(opened_at[C]) ? "never opened" : "open at [opened_at[C] / (1 SECOND)] s"], unbreathable at [isnull(u) ? "never" : "[u / (1 SECOND)] s"], suffocating at [isnull(s) ? "never" : "[s / (1 SECOND)] s"]")
		if(isnull(opened_at[C]))
			var/list/region = list()
			for(var/turf/T as anything in P.chamber_region())
				var/datum/gas_mixture/air = T.return_air()
				region += "[T.x],[T.y] [T.type] [round(air?.return_pressure(), 0.1)] kPa mix [air?.arena_id()]"
			stuck += "[P.id_tag] ([cycle_e2e_trace(P, cycle_e2e_chamber(P))]; region: [jointext(region, ", ")])"
		if(!isnull(u) && (isnull(s) || s - u > LIFE_CYCLE + 1 SECOND)) // the next breath comes within one Life cycle; the test looks once a second
			late_breath += "[P.id_tag] (unbreathable at [u / (1 SECOND)] s, suffocating at [isnull(s) ? "never" : "[s / (1 SECOND)] s"])"
	TEST_ASSERT(!length(stuck), "round [round]: [length(stuck)] of [length(airlocks)] airlocks never opened their outer door in [CYCLE_E2E_LIMIT / (1 SECOND)] s: [jointext(stuck, "; ")]")
	if(length(late_breath)) // breathing's timing is another lane's (event-driven breaths); logged here as information only
		log_test("round [round]: [length(late_breath)] players started suffocating more than one Life cycle after their chamber's air went unbreathable: [jointext(late_breath, "; ")]")

/// Every airlock cycled back in (the chambers hold air again), its player at the controller.
/datum/unit_test/airlock_cycle_end_to_end/proc/cycle_in(list/airlocks, list/players) as null
	for(var/obj/machinery/embedded_controller/radio/airlock/C as anything in airlocks)
		var/mob/living/carbon/human/H = players[C]
		H.forceMove(get_turf(C))
		var/obj/machinery/embedded_controller/radio/airlock/P = C
		P.user_command("abort")
		hc_ui(H, C, "cycle_int")
	var/waited = 0
	while(waited < CYCLE_E2E_LIMIT)
		var/busy = 0
		for(var/obj/machinery/embedded_controller/radio/airlock/C as anything in airlocks)
			var/obj/machinery/embedded_controller/radio/airlock/P = C
			if(!P.done_cycling())
				busy++
		if(!busy)
			break
		sleep(1 SECOND)
		waited += 1 SECOND
	log_test("cycled back in after [waited / (1 SECOND)] s")

#undef CYCLE_E2E_LIMIT
#undef CYCLE_E2E_UNBREATHABLE_KPA
