// Hazards through the LIVE Life sequence (not by calling the step procs): a human stands in steady air, sealed in one
// tile, long enough for its breathing, environment, radiation and chemicals steps to fall asleep; then its air, its
// body or its blood changes. The step that acts on the change must be woken by it: the effect begins within one Life
// cycle (a few seconds), long before any fallback rewake could run the step.
//
// Regression: the per-proc tests (phoron_breath_*) passed while players stood in phoron unharmed: the breathing step
// slept in steady air with a 30 s rewake and only breathed on every 4th run. Then only a visible gas woke breathers
// (its overlays changing); CO2, oxygen, heat, cold and pressure waited for 15-30 s re-checks, and the N2O test passed
// only because its 100 mol release blew the human off its tile (moving woke it). Now each sleeping step is woken by
// its inputs (life_steps.dm woken_by): the air watch, the body heat watch, the radiation writers, the reagent holders.

#if defined(UNIT_TESTS) || defined(SPACEMAN_DMM)

/// Seconds a hazard may take to act: the wake is delivered at once, the woken step runs on the mob's next Life frame
/// (at most one cycle away), and the effect shows on that run.
#define LIFE_HAZARD_LIMIT (LIFE_CYCLE_SECONDS + 2)

/datum/unit_test/life_seq/breath_hazard
	abstract_type = /datum/unit_test/life_seq/breath_hazard
	var/mob/living/carbon/human/H
	var/turf/open/T
	/// The steps that must be asleep before the change, so only a wake can act on it.
	var/list/sleepers = list("life_breathing")
	/// The species the test human is made (null: the default human).
	var/species_name //: text|null
	/// The neighbour sealed in with the test tile (setup_breather(pair = TRUE)), or null.
	var/turf/open/N
	/// The container the test human sits in (setup_breather(container =)), or null.
	var/obj/container

/// A human sealed on a floor tile with standard air, the steps in `sleepers` asleep in it.
/datum/unit_test/life_seq/breath_hazard/proc/setup_breather(with_internals = FALSE as num, pair = FALSE as num, container_type = null) as num
	// The human's body warms the tile's floor several kelvin while the Life frames run, and the map's vents move gas in their rooms meanwhile.
	var/list/run = atmos_test_find_clear_pipe_run(pair ? 2 : 1)
	if(!run)
		TEST_FAIL("no clear floor for the hazard test")
		return FALSE
	T = run[1]
	N = pair ? run[2] : null
	atmos_test_snapshot_air(T)
	if(N)
		atmos_test_snapshot_air(N)
	atmos_test_isolate_pair(T, N || T)
	atmos_test_fill_standard_air(T)
	T.air_update_turf(TRUE, FALSE)
	if(N)
		atmos_test_fill_standard_air(N)
		N.air_update_turf(TRUE, FALSE)
	H = allocate(/mob/living/carbon/human, T)
	if(species_name)
		H.set_species(species_name)
	life_test_place(H)
	if(container_type)
		container = allocate(container_type, T)
		H.forceMove(container)
	if(with_internals)
		H.equip_to_slot_or_del(new /obj/item/clothing/mask/breath(H), SLOT_ID_MASK)
		H.equip_to_slot_or_del(new /obj/item/tank/oxygen(H), SLOT_ID_BACK)
		rel_set(H, nameof(H.internal), H.get_equipped_item(SLOT_ID_BACK))
		if(!H.internal)
			TEST_FAIL("couldn't put the test human on internals")
			return FALSE
	// Steady air: let the steps run and (without internals) fall asleep.
	for(var/i in 1 to 8)
		life_test_advance(LIFE_CYCLE_SECONDS)
	if(H.loc != (container || T))
		TEST_FAIL("the test human left its sealed tile")
		return FALSE
	if(with_internals)
		return TRUE
	// A sleeper whose own rewake (a fallback, or hunger's timer) is about to fire could act on the change without a
	// wake: let it fire and fall asleep again first.
	for(var/i in 1 to 40)
		var/soon = FALSE
		for(var/key in sleepers)
			var/rewake = life_test_rewake_in(H, key)
			if(!life_test_asleep(H, key) || (rewake && rewake <= LIFE_HAZARD_LIMIT * 10))
				soon = TRUE
		if(!soon)
			break
		life_test_advance(1)
	for(var/key in sleepers)
		if(!life_test_asleep(H, key))
			TEST_FAIL("[key] never slept in steady air (awake: [jointext(life_test_awake(H), ", ")]); the test can't show it waking")
			return FALSE
		var/rewake = life_test_rewake_in(H, key)
		if(rewake && rewake <= LIFE_HAZARD_LIMIT * 10)
			TEST_FAIL("[key]'s rewake is due in [rewake / 10] s: it, not a wake, could act on the change")
			return FALSE
	return TRUE

/// Releases `moles` of `gas` into the test tile through the production API (gas_dump, as a canister does).
/datum/unit_test/life_seq/breath_hazard/proc/release(gas /*: path */, moles as num) as null
	var/datum/gas_mixture/donor = new(1000)
	donor.adjust_gas(gas, moles)
	heat_set(donor, T20C, HEAT_SOURCE_OTHER)
	gas_dump(donor, T)

/// Lets up to `limit` seconds pass, a second at a time, until check() holds. Returns the seconds it took, or 0.
/datum/unit_test/life_seq/breath_hazard/proc/wait_for(check_proc as text, limit = LIFE_HAZARD_LIMIT as num) as num
	var/waited = 0
	while(waited < limit)
		// The test clock steps neither the native gas frame nor the world watch lanes: deliver them as the live kernel's
		// phase N does every tick, then let the second pass.
		gas_level_test_deliver()
		life_test_advance(1)
		waited++
		if(call_named(src, check_proc))
			log_world("hazard [type]: acted after [waited] s")
			return waited
	return 0

/// The hazard acted, and the human was never moved (moving would wake its steps on its own).
/datum/unit_test/life_seq/breath_hazard/proc/assert_acts(check_proc as text, what as text) as null
	TEST_ASSERT(wait_for(check_proc), "[what] within [LIFE_HAZARD_LIMIT] s (awake: [jointext(life_test_awake(H), ", ")]; air watch [length(H.body?.air_subs)] sensing(s) key [H.body?.air_watch_key], levels [json_encode(H.air_watch_levels())])")
	TEST_ASSERT_EQUAL(H.loc, container || T, "the human stayed where it was (no move woke it)")

/datum/unit_test/life_seq/breath_hazard/proc/poisoned() as num
	return H.reagents.get_reagent_amount(REAGENT_ID_TOXIN) > 0 || H.bloodstr?.get_reagent_amount(REAGENT_ID_TOXIN) > 0

/datum/unit_test/life_seq/breath_hazard/proc/sedated() as num
	return H.has_status(STAT_PARALYZED)

/datum/unit_test/life_seq/breath_hazard/proc/suffocating()
	return H.alerts?["oxy"] || STATE_GET(H, breath_hazard, failed_last_breath)

/datum/unit_test/life_seq/breath_hazard/proc/short_of_breath() as num
	var/datum/physiology/P = H.body?.physiology
	return P && P.breath_quality < 1

/datum/unit_test/life_seq/breath_hazard/proc/temperature_alert()
	return H.alerts?["temp"]

/datum/unit_test/life_seq/breath_hazard/proc/pressure_alert()
	return H.alerts?["pressure"]

/// The environment exchange ran on the new air and coupled the body to it (inside the comfort range it couples nothing).
/datum/unit_test/life_seq/breath_hazard/proc/body_coupled() as num
	return H.body && (H.body.environment_conductance > 0 || H.body.surface_conductance > 0)

/// Scales the tile's air to `pressure` kPa at its own temperature and composition.
/datum/unit_test/life_seq/breath_hazard/proc/set_pressure(pressure as num) as null
	var/scale = pressure / T.turf_air().return_pressure()
	T.turf_air().set_moles(/datum/gas/oxygen, T.turf_air().get_moles(/datum/gas/oxygen) * scale)
	T.turf_air().set_moles(/datum/gas/nitrogen, T.turf_air().get_moles(/datum/gas/nitrogen) * scale)

/// Phoron filling the room poisons a breather with no internals.
/datum/unit_test/life_seq/breath_hazard/phoron

/datum/unit_test/life_seq/breath_hazard/phoron/run_life()
	if(!setup_breather())
		return
	release(/datum/gas/plasma, 2)
	assert_acts(PROC_REF(poisoned), "a human standing in phoron took no toxin")
	TEST_ASSERT(H.alerts?["tox_in_air"], "no toxin-in-air alert while breathing phoron")

/// The same room, on internals behind a breath mask: no toxin.
/datum/unit_test/life_seq/breath_hazard/phoron_internals

/datum/unit_test/life_seq/breath_hazard/phoron_internals/run_life()
	if(!setup_breather(with_internals = TRUE))
		return
	release(/datum/gas/plasma, 2)
	TEST_ASSERT(!wait_for(PROC_REF(poisoned), 3 * LIFE_CYCLE_SECONDS), "a human on internals took toxin from the room's phoron")

/// Nitrous oxide knocks a breather out. A few moles: past the paralysis level, no pressure wave to push the human
/// off its tile (the old 100 mol release woke it by moving it).
/datum/unit_test/life_seq/breath_hazard/sleeping_gas

/datum/unit_test/life_seq/breath_hazard/sleeping_gas/run_life()
	if(!setup_breather())
		return
	TEST_ASSERT(!sedated(), "the test human was already paralysed before any N2O")
	release(/datum/gas/nitrous_oxide, 3)
	assert_acts(PROC_REF(sedated), "a human standing in N2O was not knocked out (paralysed)")

/// The oxygen drained out of the room in place: the breather suffocates.
/datum/unit_test/life_seq/breath_hazard/no_oxygen

/datum/unit_test/life_seq/breath_hazard/no_oxygen/run_life()
	if(!setup_breather())
		return
	T.turf_air().set_moles(/datum/gas/oxygen, 0)
	assert_acts(PROC_REF(suffocating), "a human in air with no oxygen didn't fail a breath")

/// CO2 building up in the room (invisible): hypercapnia worsens the breath.
/datum/unit_test/life_seq/breath_hazard/carbon_dioxide

/datum/unit_test/life_seq/breath_hazard/carbon_dioxide/run_life()
	if(!setup_breather())
		return
	release(/datum/gas/carbon_dioxide, 9)
	assert_acts(PROC_REF(short_of_breath), "a human in CO2-heavy air kept full breath quality")

/// The room heats up: the breath burns and the environment exchange couples the body to the hot air.
/datum/unit_test/life_seq/breath_hazard/heat
	sleepers = list("life_breathing", "life_environment")

/datum/unit_test/life_seq/breath_hazard/heat/run_life()
	if(!setup_breather())
		return
	heat_set(T.turf_air(), 450, HEAT_SOURCE_OTHER)
	// The breath's temperature alert is cleared again by the environment exchange while the body is still comfortable, so the
	// exchange coupling the body to the air (which it skips inside the comfort range) is what shows it woke.
	assert_acts(PROC_REF(body_coupled), "the environment exchange didn't couple the body to 450 K air")

/// The room freezes: the breath frosts and the environment exchange couples the body to the cold air.
/datum/unit_test/life_seq/breath_hazard/cold
	sleepers = list("life_breathing", "life_environment")

/datum/unit_test/life_seq/breath_hazard/cold/run_life()
	if(!setup_breather())
		return
	heat_set(T.turf_air(), 150, HEAT_SOURCE_OTHER)
	// The breath's temperature alert is cleared again by the environment exchange while the body is still comfortable, so the
	// exchange coupling the body to the air (which it skips inside the comfort range) is what shows it woke.
	assert_acts(PROC_REF(body_coupled), "the environment exchange didn't couple the body to 150 K air")

/// The room's pressure falls to a hazard: the environment exchange warns.
/datum/unit_test/life_seq/breath_hazard/low_pressure
	sleepers = list("life_breathing", "life_environment")

/datum/unit_test/life_seq/breath_hazard/low_pressure/run_life()
	if(!setup_breather())
		return
	set_pressure(HAZARD_LOW_PRESSURE / 2)
	assert_acts(PROC_REF(pressure_alert), "a human in [HAZARD_LOW_PRESSURE / 2] kPa got no pressure alert")

/// The room's pressure climbs to a hazard: the environment exchange warns.
/datum/unit_test/life_seq/breath_hazard/high_pressure
	sleepers = list("life_breathing", "life_environment")

/datum/unit_test/life_seq/breath_hazard/high_pressure/run_life()
	if(!setup_breather())
		return
	set_pressure(HAZARD_HIGH_PRESSURE * 1.5)
	assert_acts(PROC_REF(pressure_alert), "a human in [HAZARD_HIGH_PRESSURE * 1.5] kPa got no pressure alert")

/// A radiation dose: the radiation step and the medical metric triggers wake on it.
/datum/unit_test/life_seq/breath_hazard/radiation
	sleepers = list("life_radiation", "life_medical")

/datum/unit_test/life_seq/breath_hazard/radiation/run_life()
	if(!setup_breather())
		return
	H.add_radiation(150)
	sched.run_pass(1e9)
	TEST_ASSERT(!life_test_asleep(H, "life_radiation"), "the dose didn't wake the radiation step")
	assert_acts(PROC_REF(irradiated), "a human given 150 rads developed no acute radiation sickness")

/datum/unit_test/life_seq/breath_hazard/proc/irradiated() as num
	return H.has_affliction(/datum/affliction/acute_radiation)

/// A reagent injected into the blood: the chemicals step wakes and metabolises it.
/datum/unit_test/life_seq/breath_hazard/injection
	sleepers = list("life_chemicals")
	var/dose = 10

/datum/unit_test/life_seq/breath_hazard/injection/run_life()
	if(!setup_breather())
		return
	H.bloodstr.add_reagent(REAGENT_ID_INAPROVALINE, dose)
	assert_acts(PROC_REF(metabolised), "an injected reagent was not metabolised")

/datum/unit_test/life_seq/breath_hazard/proc/metabolised() as num
	return H.bloodstr.get_reagent_amount(REAGENT_ID_INAPROVALINE) < 10 // the dose

/// Every Life step that can sleep declares what wakes it (woken_by: its reads and their producers). Nothing polls: the
/// only entry that is not a read is LIFE_WOKEN_BY_TIME, with its reason, and a rewake shorter than LIFE_SAFETY_RESAMPLE
/// is allowed only for such work that drifts with time.
/datum/unit_test/life_seq/steps_declare_their_wakes

/datum/unit_test/life_seq/steps_declare_their_wakes/run_life()
	var/list/mobs = list(allocate(/mob/living/carbon/human), allocate(/mob/living/simple_mob/animal/passive/mouse), allocate(/mob/living/simple_mob/animal/passive/fish), 		allocate(/mob/living/simple_mob/animal/passive/cat), allocate(/mob/living/simple_mob/slime/xenobio), allocate(/mob/living/carbon/alien/larva), allocate(/mob/living/carbon/brain))
	for(var/mob/living/L as anything in mobs)
		life_test_place(L)
		var/datum/seq_state/state = life_test_state(L)
		TEST_ASSERT_NOTNULL(state, "[L.type] is on the Life sequence")
		if(!state)
			continue
		for(var/datum/seq_step/S as anything in state.table.steps)
			if(S.anchor || S.target_kind != SEQ_TARGET_ENTITY || (!S.should_run && !S.once))
				continue // always awake, or a contributor's step
			var/where = "[L.type] [S.key]"
			if(!islist(S.woken_by) || !length(S.woken_by))
				TEST_FAIL("[where] sleeps but declares no woken_by list")
				continue
			var/list/woken_by = S.woken_by
			for(var/key in woken_by)
				if(key == LIFE_WOKEN_BY_TIME)
					var/reason = woken_by[key]
					if(!istext(reason) || length(reason) < 15)
						TEST_FAIL("[where] declares time without saying what drifts with it")
					if(!S.rewake && !S.rewake_in)
						TEST_FAIL("[where] declares time but has no rewake to follow it")
					continue
				if(!(key in S.reads))
					TEST_FAIL("[where]: woken_by names [key], which is neither among its reads nor time (nothing may poll)")
			if(!S.rewake && !S.rewake_in)
				continue
			var/delay = S.rewake ? state.seq.ask_step(L, S.rewake) : S.rewake_in
			if(delay > 0 && delay < LIFE_SAFETY_RESAMPLE && !woken_by[LIFE_WOKEN_BY_TIME])
				TEST_FAIL("[where] re-checks every [delay / 10] s, under the [LIFE_SAFETY_RESAMPLE / 10] s safety resample, without declaring work that drifts with time")

/// The former poll gaps: each input now wakes its sleeping step the moment it changes (a tracked setter, a published key
/// or a relation), and the step acts on its next run.
/datum/unit_test/life_seq/former_polls_wake
	var/mob/living/carbon/human/H

/// Lets the human's steps run in steady air until `key` sleeps. FALSE (and a failure) if it never does.
/datum/unit_test/life_seq/former_polls_wake/proc/until_asleep(key as text) as num
	for(var/i in 1 to 12)
		if(life_test_asleep(H, key))
			return TRUE
		life_test_advance(LIFE_CYCLE_SECONDS)
	TEST_FAIL("[key] never slept (awake: [jointext(life_test_awake(H), ", ")])")
	return FALSE

/datum/unit_test/life_seq/former_polls_wake/proc/woke(key as text, what as text) as null
	TEST_ASSERT(!life_test_asleep(H, key), "[what] didn't wake [key]")

/datum/unit_test/life_seq/former_polls_wake/run_life()
	H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(life_test_place(H), "no floor for the test human")
	// Identity: the real name, then a disfigured face.
	if(until_asleep("life_visible_name"))
		H.set_real_name("Wake Test Name")
		woke("life_visible_name", "set_real_name()")
		life_test_advance(LIFE_CYCLE_SECONDS)
		TEST_ASSERT_EQUAL(H.name, "Wake Test Name", "the visible name followed the real name on the woken run")
	if(until_asleep("life_visible_name"))
		var/obj/item/organ/external/head = H.get_organ(BP_HEAD)
		head?.set_disfigured(TRUE)
		woke("life_visible_name", "a disfigured face")
		life_test_advance(LIFE_CYCLE_SECONDS)
		TEST_ASSERT_EQUAL(H.name, "Unknown", "a disfigured face hides the name on the woken run")
		head?.set_disfigured(FALSE)
	// The ground: the floor under it replaced, its area's gravity switched.
	if(until_asleep("life_fall"))
		var/turf/T = H.loc
		T.ChangeTurf(T.type)
		woke("life_fall", "the turf under it replaced")
	if(until_asleep("life_movement"))
		var/area/A = get_area(H)
		A.gravitychange(A.has_gravity)
		woke("life_movement", "gravitychange()")
	// Tracked vars.
	if(until_asleep("life_phobias"))
		H.set_phobias(H.phobias | NYCTOPHOBIA)
		woke("life_phobias", "set_phobias()")
		H.set_phobias(0)
	if(until_asleep("life_heartbeat"))
		H.set_pulse(H.pulse == PULSE_FAST ? PULSE_NORM : PULSE_FAST)
		woke("life_heartbeat", "set_pulse()")

/// Phoron balance: a breath of it burns from the first one, scaled with its partial pressure (breathe_poison()). Before:
/// one unit of toxin reagent a breath, a breath every 4th frame, ~0.2 injury in the first 12 s at 2 kPa. Now ~6 a breath.
/datum/unit_test/life_seq/breath_hazard/phoron_injures_fast
	var/toxin_taken = 0

/datum/unit_test/life_seq/breath_hazard/phoron_injures_fast/proc/on_injured(datum/act/notice/A) as null
	var/datum/notice/living_injured/event = A
	if(event.kind == INJURY_TOXIN)
		toxin_taken += event.applied

/datum/unit_test/life_seq/breath_hazard/phoron_injures_fast/proc/injured_enough() as num
	return toxin_taken >= 5

/datum/unit_test/life_seq/breath_hazard/phoron_injures_fast/run_life()
	if(!setup_breather())
		return
	observe(H, /datum/notice/living_injured, src, then(PROC_REF(on_injured)))
	release(/datum/gas/plasma, 2) // about 2 kPa on the tile
	var/took = wait_for(PROC_REF(injured_enough), 12)
	log_world("phoron_injures_fast: [toxin_taken] toxin injury after [took || 12] s at [round(air_watch_reading(T.turf_air(), CH_GAS_PLASMA_KPA), 0.01)] kPa")
	TEST_ASSERT(took, "2 kPa of phoron did only [toxin_taken] toxin injury in 12 s (wanted 5+)")
	// More phoron burns harder.
	var/before = toxin_taken
	release(/datum/gas/plasma, 8)
	wait_for(PROC_REF(never), 2 * LIFE_CYCLE_SECONDS)
	TEST_ASSERT((toxin_taken - before) > 6, "10 kPa of phoron burnt no harder than 2 ([toxin_taken - before] over two breaths)")
	unobserve(H, /datum/notice/living_injured, src)

/datum/unit_test/life_seq/breath_hazard/proc/never() as num
	return FALSE

/// The same phoron, on internals behind a mask: no toxin injury at all.
/datum/unit_test/life_seq/breath_hazard/phoron_injures_fast/internals

/datum/unit_test/life_seq/breath_hazard/phoron_injures_fast/internals/run_life()
	if(!setup_breather(with_internals = TRUE))
		return
	observe(H, /datum/notice/living_injured, src, then(PROC_REF(on_injured)))
	release(/datum/gas/plasma, 2)
	wait_for(PROC_REF(never), 12)
	TEST_ASSERT_EQUAL(toxin_taken, 0, "a human on internals was burnt by the room's phoron")
	unobserve(H, /datum/notice/living_injured, src)

/// A skin breather lives on oxygen and CO2 together: in CO2-rich air with no oxygen it is fine and its breathing sleeps; the
/// CO2 draining away (oxygen unchanged, so no single-gas band moves) must still wake it (the summed O2+CO2 band).
/datum/unit_test/life_seq/breath_hazard/skin_breather_sum
	species_name = SPECIES_ALRAUNE

/datum/unit_test/life_seq/breath_hazard/skin_breather_sum/run_life()
	if(!setup_breather())
		return
	// Swap the room to nitrogen and CO2 (no oxygen), then let breathing sleep again.
	var/o2 = T.turf_air().get_moles(/datum/gas/oxygen)
	T.turf_air().set_moles(/datum/gas/oxygen, 0)
	T.turf_air().set_moles(/datum/gas/carbon_dioxide, o2 * 1.3)
	for(var/i in 1 to 12)
		gas_level_test_deliver()
		life_test_advance(LIFE_CYCLE_SECONDS)
		if(life_test_asleep(H, "life_breathing") && !suffocating())
			break
	TEST_ASSERT(!suffocating(), "an alraune suffocated in CO2-rich air")
	if(!life_test_asleep(H, "life_breathing"))
		TEST_FAIL("the alraune's breathing never slept in CO2 air (awake: [jointext(life_test_awake(H), ", ")])")
		return
	T.turf_air().set_moles(/datum/gas/carbon_dioxide, 0)
	assert_acts(PROC_REF(suffocating), "an alraune whose CO2 drained away (no oxygen) didn't fail a breath")

/// A human in a closet: the steps that read the air sleep on a watch on the air the closet passes through, and phoron
/// filling the room outside still poisons it at once.
/datum/unit_test/life_seq/breath_hazard/in_closet

/datum/unit_test/life_seq/breath_hazard/in_closet/run_life()
	if(!setup_breather(container_type = /obj/structure/closet))
		return
	TEST_ASSERT(length(H.body?.air_subs), "a human in a closet has an air watch")
	release(/datum/gas/plasma, 2)
	assert_acts(PROC_REF(poisoned), "a human in a closet in a phoron-filled room took no toxin")

/// A human's air watch covers the neighbouring air its environment exchange averages (the plume temperature).
/datum/unit_test/life_seq/breath_hazard/plume_watched
	sleepers = list("life_breathing", "life_environment")

/datum/unit_test/life_seq/breath_hazard/plume_watched/run_life()
	if(!setup_breather(pair = TRUE))
		return
	var/datum/gas_mixture/around = N.return_air()
	TEST_ASSERT(findtext(H.body?.air_watch_key, "|[around.arena_id()]"), "the air watch ([H.body?.air_watch_key]) covers the neighbour's air ([around.arena_id()])")
	heat_set(around, 500, HEAT_SOURCE_OTHER)
	assert_acts(PROC_REF(body_coupled), "the environment exchange didn't follow a neighbouring tile heating to 500 K")

/// A door opening beside a sleeping human re-arms its air watch. The door is a change of what blocks the air, which no band crossing reports: the
/// watch has to be moved by the change itself (turf/air_structure_changed()), with no Life step run between the door and the check.
/datum/unit_test/life_seq/breath_hazard/door_beside_sleeper
	sleepers = list("life_breathing", "life_environment")

/datum/unit_test/life_seq/breath_hazard/door_beside_sleeper/run_life()
	if(!setup_breather(pair = TRUE))
		return
	var/obj/machinery/door/firedoor/F = allocate(/obj/machinery/door/firedoor, N)
	F.set_density(TRUE)
	F.update_nearby_tiles()
	var/datum/gas_mixture/beside = N.return_air()
	var/closed_key = H.body?.air_watch_key
	TEST_ASSERT(closed_key, "the human has an air watch")
	TEST_ASSERT(!findtext(closed_key, "|[beside.arena_id()]"), "with the door closed the neighbour's air is not in the watch ([closed_key])")
	var/steps_before = life_test_frames(H)
	F.set_density(FALSE)
	F.update_nearby_tiles()
	TEST_ASSERT_EQUAL(life_test_frames(H), steps_before, "no Life frame ran for the door")
	TEST_ASSERT(findtext(H.body?.air_watch_key, "|[beside.arena_id()]"), "the open door put the neighbour's air in the watch ([H.body?.air_watch_key]); [door_watch_report(F)]")
	TEST_ASSERT(!life_test_asleep(H, "life_environment"), "and the environment step that averaged the old set is awake")
	F.set_density(TRUE)
	F.update_nearby_tiles()
	TEST_ASSERT(!findtext(H.body?.air_watch_key, "|[beside.arena_id()]"), "the closed door takes it out again ([H.body?.air_watch_key])")

/// What a door that did not move the watch needs to be diagnosed from: the door and its tile as the air sees them, and the neighbours Rust lists
/// for the human's tile (the watch is built from them).
/datum/unit_test/life_seq/breath_hazard/door_beside_sleeper/proc/door_watch_report(obj/machinery/door/F) as text
	var/list/out = list()
	out += "door density [F.density], pass mode [F.can_atmos_pass], on [F.loc] ([N.x],[N.y],[N.z]) [N.type]"
	out += "its tile blocks [N.blocks_air ? "all air" : "mask [N.air_block_mask()]"], has air [N.heat_has_air()], mixture arena id [N.turf_air()?.arena_id()] [N.turf_air() ? N.turf_air().type : "none"]"
	var/list/listed = list()
	for(var/turf/other as anything in vg_atmos_adjacent_turfs(T))
		listed += "([other.x],[other.y],[other.z])"
	out += "Rust lists [length(listed)] neighbour(s) of the human's tile ([T.x],[T.y],[T.z]): [jointext(listed, " ")]; the two tiles share air: [vg_atmos_turfs_share(T, N)]"
	out += "air_watch=[!!length(H.body?.air_subs)] around=[length(H.air_watch_around())]"
	return jointext(out, "; ")

/// Lets one tick pass after delivering what the gas change published: what breath_soon() scheduled runs on it.
/datum/unit_test/life_seq/breath_hazard/proc/one_frame() as null
	gas_level_test_deliver()
	test_time(world.tick_lag)
	life_test_drain()

/// Empties `where`'s air in place (pumped to vacuum).
/datum/unit_test/life_seq/breath_hazard/proc/pump_to_vacuum(turf/open/where) as null
	for(var/gas in list(/datum/gas/oxygen, /datum/gas/nitrogen, /datum/gas/carbon_dioxide, /datum/gas/plasma))
		where.turf_air().set_moles(gas, 0)

/// A human in steady air for a minute, its tile then pumped to vacuum: the oxygen alert is up within one tick, not on
/// the next Life frame (breathing is woken by the air watch and runs at once: breath_soon()).
/datum/unit_test/life_seq/breath_hazard/vacuum_alert_at_once

/datum/unit_test/life_seq/breath_hazard/vacuum_alert_at_once/run_life()
	if(!setup_breather())
		return
	life_test_advance(12) // past a minute of steady air in all
	if(!life_test_asleep(H, "life_breathing"))
		TEST_FAIL("breathing is awake in steady air; the test can't show the wake")
		return
	TEST_ASSERT(!H.alerts?["oxy"], "no oxygen alert in steady air")
	pump_to_vacuum(T)
	one_frame()
	TEST_ASSERT(H.alerts?["oxy"], "no oxygen alert one tick after the tile was pumped to vacuum (awake: [jointext(life_test_awake(H), ", ")]; air watch key [H.body?.air_watch_key])")
	TEST_ASSERT_EQUAL(H.loc, T, "the human stayed where it was (no move woke it)")

/// Walking from steady air into a vacuum tile: the oxygen alert is up within one tick of the step.
/datum/unit_test/life_seq/breath_hazard/walk_into_vacuum

/datum/unit_test/life_seq/breath_hazard/walk_into_vacuum/run_life()
	if(!setup_breather(pair = TRUE))
		return
	life_test_advance(12)
	// The two tiles share air: no gas frame may run between emptying the neighbour and the step (it would thin the human's
	// own tile), so the step comes at once and the tick after it lets no gas move.
	TEST_ASSERT(!H.alerts?["oxy"], "no oxygen alert before the step (still on breathable air)")
	pump_to_vacuum(N)
	H.Move(N, get_dir(T, N))
	if(H.loc != N)
		H.forceMove(N) // a move delay refused the step: place it, Moved() runs either way
	test_time(world.tick_lag)
	life_test_drain()
	TEST_ASSERT_EQUAL(H.loc, N, "the human stepped onto the vacuum tile")
	TEST_ASSERT(H.alerts?["oxy"], "no oxygen alert one tick after walking into vacuum (awake: [jointext(life_test_awake(H), ", ")])")
	TEST_ASSERT(H.alerts?["pressure"], "no pressure alert one tick after walking into vacuum")

/// The first effect of a change to the human's air or body shows one tick after it, not on the next Life frame
/// (air_hazard_now()): the air watch's or body heat watch's crossing runs the steps that read them at once.
/datum/unit_test/life_seq/breath_hazard/proc/assert_at_once(check_proc as text, what as text) as null
	one_frame()
	TEST_ASSERT(call_named(src, check_proc), "[what] one tick after the change (awake: [jointext(life_test_awake(H), ", ")]; air watch key [H.body?.air_watch_key])")
	TEST_ASSERT_EQUAL(H.loc, container || T, "the human stayed where it was (no move woke it)")

/// Fire in the room (the tile's air at 1000 K): the environment exchange couples the body to it at once.
/datum/unit_test/life_seq/breath_hazard/fire_at_once
	sleepers = list("life_breathing", "life_environment")

/datum/unit_test/life_seq/breath_hazard/fire_at_once/run_life()
	if(!setup_breather())
		return
	heat_set(T.turf_air(), 1000, HEAT_SOURCE_OTHER)
	assert_at_once(PROC_REF(body_coupled), "the environment exchange coupled the body to 1000 K air")

/// The room freezing: coupled at once.
/datum/unit_test/life_seq/breath_hazard/cold_at_once
	sleepers = list("life_breathing", "life_environment")

/datum/unit_test/life_seq/breath_hazard/cold_at_once/run_life()
	if(!setup_breather())
		return
	heat_set(T.turf_air(), 150, HEAT_SOURCE_OTHER)
	assert_at_once(PROC_REF(body_coupled), "the environment exchange coupled the body to 150 K air")

/// Low pressure: the pressure alert at once.
/datum/unit_test/life_seq/breath_hazard/low_pressure_at_once
	sleepers = list("life_breathing", "life_environment")

/datum/unit_test/life_seq/breath_hazard/low_pressure_at_once/run_life()
	if(!setup_breather())
		return
	set_pressure(HAZARD_LOW_PRESSURE / 2)
	assert_at_once(PROC_REF(pressure_alert), "a pressure alert at [HAZARD_LOW_PRESSURE / 2] kPa")

/// High pressure: the pressure alert at once.
/datum/unit_test/life_seq/breath_hazard/high_pressure_at_once
	sleepers = list("life_breathing", "life_environment")

/datum/unit_test/life_seq/breath_hazard/high_pressure_at_once/run_life()
	if(!setup_breather())
		return
	set_pressure(HAZARD_HIGH_PRESSURE * 1.5)
	assert_at_once(PROC_REF(pressure_alert), "a pressure alert at [HAZARD_HIGH_PRESSURE * 1.5] kPa")

/// The body overheating past the species' first heat level: the body temperature alert at once (the body heat watch).
/datum/unit_test/life_seq/breath_hazard/body_heat_alert_at_once
	sleepers = list("life_environment")

/datum/unit_test/life_seq/breath_hazard/body_heat_alert_at_once/run_life()
	if(!setup_breather())
		return
	H.set_bodytemperature(H.species.heat_level_1 + 5)
	assert_at_once(PROC_REF(temperature_alert), "a body temperature alert at [H.species.heat_level_1 + 5] K")

/// A simple mob (a cat) walking from steady air into vacuum: its oxygen alert is up within one tick of the step (its
/// environment step reads its gas limits; the move compares the new air against its watch's bands).
/datum/unit_test/life_seq/breath_hazard/simple_mob_walk_into_vacuum

/datum/unit_test/life_seq/breath_hazard/simple_mob_walk_into_vacuum/run_life()
	var/list/run = atmos_test_find_clear_pipe_run(2)
	if(!run)
		TEST_FAIL("no clear floor for the test")
		return
	T = run[1]
	N = run[2]
	atmos_test_snapshot_air(T)
	atmos_test_snapshot_air(N)
	atmos_test_isolate_pair(T, N)
	atmos_test_fill_standard_air(T)
	atmos_test_fill_standard_air(N)
	T.air_update_turf(TRUE, FALSE)
	N.air_update_turf(TRUE, FALSE)
	var/mob/living/simple_mob/animal/passive/cat/C = allocate(/mob/living/simple_mob/animal/passive/cat, T)
	life_test_place(C)
	C.forceMove(T)
	for(var/i in 1 to 10)
		life_test_advance(LIFE_CYCLE_SECONDS)
	TEST_ASSERT(C.body?.air_watch_own, "the cat has an air watch")
	// The cat wanders: put it back on its own tile (no gas frame runs between here and the step, so both tiles keep their air).
	C.forceMove(T)
	TEST_ASSERT(!C.alerts?["oxy"], "no oxygen alert in steady air")
	pump_to_vacuum(N)
	C.forceMove(N)
	test_time(world.tick_lag)
	life_test_drain()
	TEST_ASSERT(C.alerts?["oxy"], "no oxygen alert on the cat one tick after it walked into vacuum (min_oxy [C.min_oxy]; on the vacuum tile [C.loc == N]; its O2 [N.turf_air().get_moles(/datum/gas/oxygen)] mol; watch bands [json_encode(C.body?.air_watch_own)]; air steps last ran at [STATE_GET(C, breath_hazard, air_hazard_at)]; env step asleep [life_test_asleep(C, "life_environment")])")

#undef LIFE_HAZARD_LIMIT

#endif
