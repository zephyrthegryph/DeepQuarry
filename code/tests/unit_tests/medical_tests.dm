// Unit tests for the FluffStation medical condition system.
//
// The framework spins up a test world, allocates per-test objects, runs
// Run() on each /datum/unit_test, and reports pass/fail to clean_run.lk.
//
// Why use it: tick-driven medical conditions are otherwise testable only
// by attaching to a live server with admin verbs. The unit-test loop
// lets me invoke tick() directly N times in a controlled
// scenario and assert severity behavior without waiting on the SS clock.

// --- spawn + tick smoke test ----------------------------------------------

/datum/unit_test/medical_dirty_domains_wake_exactly

/datum/unit_test/medical_dirty_domains_wake_exactly/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	H.body.set_dirty(H.body.dirty & (~BODY_DIRTY_CONDITIONS))
	var/obj/item/organ/internal/heart = H.organ_in(O_HEART)
	TEST_ASSERT_NOTNULL(heart, "test human has no heart")
	H.injure(INJURY_BLUNT, 1, heart, flags = INJURE_IGNORE_RESISTANCE | INJURE_SILENT)
	TEST_ASSERT(H.body.dirty & BODY_DIRTY_ORGANS, "organ damage did not invalidate organ conditions")
	H.body.set_dirty(H.body.dirty & (~BODY_DIRTY_CONDITIONS))
	H.bloodstr.add_reagent(REAGENT_ID_INAPROVALINE, 1)
	TEST_ASSERT(H.body.dirty & BODY_DIRTY_CHEMS, "bloodstream mutation did not invalidate chem conditions")
	TEST_ASSERT(H.body.dirty & BODY_DIRTY_TREATMENT, "bloodstream mutation did not invalidate the treatment snapshot")
	H.body.set_dirty(H.body.dirty & (~BODY_DIRTY_CONDITIONS))
	STATE_SET(H, vitals_slot, last_bodytemperature, -1)
	H.refresh_metric_dirty_state()
	TEST_ASSERT(H.body.dirty & BODY_DIRTY_METRICS, "metric signature change did not invalidate metric conditions")
	H.process_dirty_medical_conditions()
	TEST_ASSERT(!(H.body.dirty & BODY_DIRTY_CONDITIONS), "processing should consume the condition domains")

/datum/unit_test/medical_condition_spawn

/datum/unit_test/medical_condition_spawn/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT_NOTNULL(H, "couldn't allocate test human")

	var/obj/item/organ/external/chest = H.get_organ(BP_TORSO)
	TEST_ASSERT_NOTNULL(chest, "test human has no torso organ")

	// Spawn a condition directly (skips cascade RNG).
	var/datum/affliction/internal_hemorrhage/C = H.body.afflict(/datum/affliction/internal_hemorrhage, chest)
	TEST_ASSERT_NOTNULL(C, "internal_hemorrhage could not be afflicted")

	var/list/found = H.get_afflictions()
	TEST_ASSERT_EQUAL(length(found), 1, "expected exactly one condition after spawn")
	TEST_ASSERT_EQUAL(found[1], C, "get_afflictions did not return the spawned condition")

// --- tick raises severity --------------------------------------

/datum/unit_test/medical_condition_tick_raises_severity

/datum/unit_test/medical_condition_tick_raises_severity/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/organ/external/chest = H.get_organ(BP_TORSO)
	TEST_ASSERT_NOTNULL(chest, "test human has no torso organ")

	var/datum/affliction/internal_hemorrhage/C = H.body.afflict(/datum/affliction/internal_hemorrhage, chest)
	TEST_ASSERT_NOTNULL(C, "internal_hemorrhage could not be afflicted")

	var/start = C.severity
	C.tick()
	var/after_one = C.severity
	TEST_ASSERT(after_one > start, "first tick did not raise severity ([start] -> [after_one])")

	C.tick()
	var/after_two = C.severity
	TEST_ASSERT(after_two > after_one, "second tick did not raise severity ([after_one] -> [after_two])")

	// Ten more ticks: severity should keep climbing as long as no cure
	// is in body and reagent vars haven't been touched.
	for(var/i in 1 to 10)
		C.tick()
	TEST_ASSERT(C.severity > after_two, "ten ticks did not raise severity further")
	TEST_ASSERT(C.severity <= 100, "severity exceeded terminal cap")

// --- the body's Life tick actually ticks afflictions ---------------------
// Afflictions live in the body, not on organs: body.life_tick() is the one
// place they progress. Catches a body that stops dispatching to afflictions
// located on attached limbs.

/datum/unit_test/medical_external_process_ticks_conditions

/datum/unit_test/medical_external_process_ticks_conditions/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/organ/external/chest = H.get_organ(BP_TORSO)
	TEST_ASSERT_NOTNULL(chest, "no torso")
	TEST_ASSERT_EQUAL(chest.owner, H, "torso should have owner set")

	var/datum/affliction/internal_hemorrhage/C = H.body.afflict(/datum/affliction/internal_hemorrhage, chest)
	TEST_ASSERT_NOTNULL(C, "internal_hemorrhage could not be afflicted")

	var/start = C.severity
	H.body.life_tick()
	TEST_ASSERT(C.severity > start, "body.life_tick() should tick afflictions located on attached limbs ([start] -> [C.severity])")

// --- afflictions find their location through the body ---------------------

/datum/unit_test/medical_afflict_locates_on_organ

/datum/unit_test/medical_afflict_locates_on_organ/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/organ/external/chest = H.get_organ(BP_TORSO)

	var/datum/affliction/internal_hemorrhage/C = H.body.afflict(/datum/affliction/internal_hemorrhage, chest)
	TEST_ASSERT_NOTNULL(C, "internal_hemorrhage could not be afflicted")

	TEST_ASSERT_EQUAL(C.location, chest, "afflict() should locate the affliction on the chosen organ")
	TEST_ASSERT_EQUAL(H.body.find_affliction(/datum/affliction/internal_hemorrhage, chest), C, "find_affliction should resolve the affliction at its location")
	TEST_ASSERT(C in chest.afflictions_here(), "afflictions_here() should list afflictions located on the organ")
	TEST_ASSERT_EQUAL(H.body.afflict(/datum/affliction/internal_hemorrhage, chest), C, "afflict() must be idempotent per (type, location)")
	TEST_ASSERT_EQUAL(length(H.body.afflictions_of(/datum/affliction/internal_hemorrhage)), 1, "a repeated afflict() must not stack a second copy")

// --- cure_by reagent reduces severity ------------------------------------

/datum/unit_test/medical_condition_cure_reagent_lowers_severity

/datum/unit_test/medical_condition_cure_reagent_lowers_severity/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/organ/external/chest = H.get_organ(BP_TORSO)

	var/datum/affliction/internal_hemorrhage/C = H.body.afflict(/datum/affliction/internal_hemorrhage, chest)
	TEST_ASSERT_NOTNULL(C, "internal_hemorrhage could not be afflicted")

	// Bring severity up first.
	for(var/i in 1 to 10)
		C.tick()
	var/before_cure = C.severity
	TEST_ASSERT(before_cure > 0, "severity must rise above 0 before testing cure")

	// Inject a strong dose of cure reagent into the bloodstream and tick.
	// bicaridine cures internal_hemorrhage at 1.4/tick — more than the
	// 0.25/tick passive rise. Severity should fall.
	H.bloodstr.add_reagent(REAGENT_ID_BICARIDINE, 50)
	for(var/i in 1 to 5)
		C.tick()
	TEST_ASSERT(C.severity < before_cure, "cure reagent did not lower severity ([before_cure] -> [C.severity])")


// Ingested cures (pills / drinks) need to lower severity the same as
// injections. This regression-tests the bug where conditions only
// checked bloodstr — ingested chems transfer to bloodstr and get
// consumed within the same Life tick, so by the time tick
// ran, bloodstr was empty even though the patient had a full stomach
// of medicine. Fix: reagent_present() checks ingested as well.

/datum/unit_test/medical_condition_cure_ingested_lowers_severity

/datum/unit_test/medical_condition_cure_ingested_lowers_severity/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/datum/affliction/internal_hemorrhage/C = _spawn_affliction_on(H, BP_TORSO, /datum/affliction/internal_hemorrhage)
	TEST_ASSERT_NOTNULL(C, "spawn failed")

	for(var/i in 1 to 10)
		C.tick()
	var/before_cure = C.severity
	TEST_ASSERT(before_cure > 0, "severity must rise above 0 before testing cure")

	// Put the chem in the gut — that's where it lands when a player
	// swallows a pill. Bloodstr is empty.
	H.ingested.add_reagent(REAGENT_ID_BICARIDINE, 50)
	TEST_ASSERT(!H.bloodstr.has_reagent(REAGENT_ID_BICARIDINE), "bloodstr should be empty pre-tick (chem is in gut)")
	for(var/i in 1 to 5)
		C.tick()
	TEST_ASSERT(C.severity < before_cure, "swallowed cure should lower severity ([before_cure] -> [C.severity])")

// --- injury triggers from limb damage cascades ----------------------------

/datum/unit_test/medical_cascade_via_limb_damage

/datum/unit_test/medical_cascade_via_limb_damage/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/organ/external/chest = H.get_organ(BP_TORSO)

	// Hit with sharp brute 50 — internal_hemorrhage rule is `sharp && damage >= 5`,
	// 40% prob. Run many times to confirm at least one spawn.
	var/sawit = FALSE
	for(var/i in 1 to 40)
		chest.check_damage_cascades(CUT, 50)
		for(var/datum/affliction/c in chest.afflictions_here())
			if(istype(c, /datum/affliction/internal_hemorrhage))
				sawit = TRUE
				break
		if(sawit)
			break
	TEST_ASSERT(sawit, "no internal_hemorrhage spawned across 40 cascade rolls")

// --- organ damage at high severity --------------------------------------

/datum/unit_test/medical_high_severity_damages_organ

/datum/unit_test/medical_high_severity_damages_organ/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/organ/external/chest = H.get_organ(BP_TORSO)
	var/obj/item/organ/internal/heart/heart = H.organ_in(O_HEART)
	TEST_ASSERT_NOTNULL(heart, "test human has no heart")

	var/datum/affliction/heart_damage/C = H.body.afflict(/datum/affliction/heart_damage, chest)
	TEST_ASSERT_NOTNULL(C, "heart_damage could not be afflicted")
	C.set_severity(90)

	var/heart_dmg_before = heart.damage
	_tick_n(C, 5)
	TEST_ASSERT(heart.damage > heart_dmg_before, "heart_damage at severity 90 should damage the heart ([heart_dmg_before] -> [heart.damage])")

// --- high-severity hypovolemic_shock starves the tissues ------------------

/datum/unit_test/medical_high_severity_oxy_damage

/datum/unit_test/medical_high_severity_oxy_damage/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/organ/external/chest = H.get_organ(BP_TORSO)

	var/datum/affliction/hypovolemic_shock/C = H.body.afflict(/datum/affliction/hypovolemic_shock, chest)
	TEST_ASSERT_NOTNULL(C, "hypovolemic_shock could not be afflicted")
	C.set_severity(90)

	var/oxy_before = H.oxygen_debt()
	_tick_n(C, 5)
	for(var/i in 1 to 5)
		H.body.physiology_tick(2)
	TEST_ASSERT(H.oxygen_debt() > oxy_before, "hypovolemic_shock at severity 90 should cause oxygen debt ([oxy_before] -> [H.oxygen_debt()])")

// --- shared helpers ------------------------------------------------------

/datum/unit_test/proc/_spawn_affliction_on(mob/living/carbon/human/H, organ_tag as text, condition_type /*: path */) as /datum/affliction
	var/obj/item/organ/O = H.get_organ(organ_tag)
	if(!O)
		// Internal-organ tags (O_HEART, O_LUNGS, O_BRAIN, O_EYES, etc.)
		// aren't returned by get_organ() — that one resolves external
		// limbs only. Fall back to the keyed organ slots (organ_in).
		O = H.organ_in(organ_tag)
	if(!O)
		return null
	return H.body.afflict(condition_type, O)

/datum/unit_test/proc/_tick_n(datum/affliction/C, n as num) as null
	for(var/i in 1 to n)
		C.tick()

// --- ischemic multi-organ damage -----------------------------------------

/datum/unit_test/medical_ischemia_damages_organs

/datum/unit_test/medical_ischemia_damages_organs/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/organ/internal/liver = H.organ_in(O_LIVER)
	var/obj/item/organ/internal/kidneys = H.organ_in(O_KIDNEYS)
	TEST_ASSERT_NOTNULL(liver, "no liver")
	TEST_ASSERT_NOTNULL(kidneys, "no kidneys")

	// Push the oxygen debt above the ischemia threshold.
	H.add_oxygen_debt(50, "unit test")
	TEST_ASSERT(H.oxygen_debt() >= 50, "explicit oxygen debt did not land")
	var/liver_before = liver.damage
	var/kidney_before = kidneys.damage
	for(var/i in 1 to 30)  // probabilistic per tick, run several
		H.check_ischemic_damage()
	TEST_ASSERT(liver.damage > liver_before, "sustained hypoxia should damage the liver ([liver_before] -> [liver.damage])")
	TEST_ASSERT(kidneys.damage > kidney_before, "sustained hypoxia should damage the kidneys ([kidney_before] -> [kidneys.damage])")

// --- emergent organ-failure conditions -----------------------------------

/datum/unit_test/medical_organ_failure_emergent

/datum/unit_test/medical_organ_failure_emergent/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/organ/internal/liver = H.organ_in(O_LIVER)
	var/obj/item/organ/internal/kidneys = H.organ_in(O_KIDNEYS)

	test_set_organ_damage(liver, liver.max_damage * 0.75)
	test_set_organ_damage(kidneys, kidneys.max_damage * 0.75)
	H.check_emergent_conditions()

	var/saw_hep = FALSE
	for(var/datum/affliction/c in liver.afflictions_here())
		if(istype(c, /datum/affliction/hepatic_failure))
			saw_hep = TRUE
			break
	TEST_ASSERT(saw_hep, "75% liver damage should spawn hepatic_failure")

	var/saw_ren = FALSE
	for(var/datum/affliction/c in kidneys.afflictions_here())
		if(istype(c, /datum/affliction/renal_failure))
			saw_ren = TRUE
			break
	TEST_ASSERT(saw_ren, "75% kidney damage should spawn renal_failure")

// --- chain: infection ----------------------------------------------------

/datum/unit_test/medical_chain_infection

/datum/unit_test/medical_chain_infection/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/organ/external/chest = H.get_organ(BP_TORSO)
	TEST_ASSERT_NOTNULL(chest, "no chest organ")

	// Spawn wound_infection and tick until severity crosses cascade_at (70).
	// Force severity directly so the test doesn't have to wait through
	// the natural progression curve.
	var/datum/affliction/wound_infection/wi = _spawn_affliction_on(H, BP_TORSO, /datum/affliction/wound_infection)
	TEST_ASSERT_NOTNULL(wi, "wound_infection didn't spawn")
	wi.set_severity(70.0)
	// Cascade rolls at 60% per tick once severity ≥ cascade_at. Force
	// a few ticks; cellulitis should appear.
	var/saw_cellulitis = FALSE
	for(var/i in 1 to 30)
		wi.tick()
		for(var/datum/affliction/c in chest.afflictions_here())
			if(istype(c, /datum/affliction/cellulitis))
				saw_cellulitis = TRUE
				break
		if(saw_cellulitis)
			break
	TEST_ASSERT(saw_cellulitis, "wound_infection did not cascade to cellulitis after 30 ticks at threshold")

	// Force cellulitis severity high, tick until sepsis spawns.
	for(var/datum/affliction/cellulitis/c in chest.afflictions_here())
		c.set_severity(80)
	var/saw_sepsis = FALSE
	for(var/i in 1 to 30)
		for(var/datum/affliction/cellulitis/c in chest.afflictions_here())
			c.tick()
		for(var/datum/affliction/c in chest.afflictions_here())
			if(istype(c, /datum/affliction/sepsis))
				saw_sepsis = TRUE
				break
		if(saw_sepsis)
			break
	TEST_ASSERT(saw_sepsis, "cellulitis did not cascade to sepsis")

	// And sepsis → septic_shock.
	for(var/datum/affliction/sepsis/c in chest.afflictions_here())
		c.set_severity(75)
	var/saw_shock = FALSE
	for(var/i in 1 to 30)
		for(var/datum/affliction/sepsis/c in chest.afflictions_here())
			c.tick()
		for(var/datum/affliction/c in chest.afflictions_here())
			if(istype(c, /datum/affliction/septic_shock))
				saw_shock = TRUE
				break
		if(saw_shock)
			break
	TEST_ASSERT(saw_shock, "sepsis did not cascade to septic_shock")

// --- chain: brain ---------------------------------------------------------

/datum/unit_test/medical_chain_brain

/datum/unit_test/medical_chain_brain/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/organ/external/head = H.get_organ(BP_HEAD)
	TEST_ASSERT_NOTNULL(head, "no head organ")

	// First head hit: should spawn concussion. Force prob via many tries.
	var/saw_concussion = FALSE
	for(var/i in 1 to 40)
		head.check_damage_cascades(BRUISE, 10)
		for(var/datum/affliction/c in head.afflictions_here())
			if(istype(c, /datum/affliction/concussion))
				saw_concussion = TRUE
				break
		if(saw_concussion)
			break
	TEST_ASSERT(saw_concussion, "first head hit didn't spawn concussion")

	// Second head hit while concussion active: should spawn subdural_hematoma.
	var/saw_subdural = FALSE
	for(var/i in 1 to 40)
		head.check_damage_cascades(BRUISE, 10)
		for(var/datum/affliction/c in head.afflictions_here())
			if(istype(c, /datum/affliction/subdural_hematoma))
				saw_subdural = TRUE
				break
		if(saw_subdural)
			break
	TEST_ASSERT(saw_subdural, "second head hit didn't spawn subdural_hematoma")

	// brain_damage Critical stage is damage-emergent at >80% brain damage.
	var/obj/item/organ/internal/brain/brain = H.organ_in(O_BRAIN)
	TEST_ASSERT_NOTNULL(brain, "no brain organ")
	test_set_organ_damage(brain, brain.max_damage * 0.85)
	H.check_emergent_conditions()
	var/datum/affliction/brain_damage/bd
	for(var/datum/affliction/c in brain.afflictions_here())
		if(istype(c, /datum/affliction/brain_damage))
			bd = c
			break
	TEST_ASSERT_NOTNULL(bd, "85% brain damage should spawn brain_damage via emergent system")
	TEST_ASSERT_EQUAL(bd.stage, "Critical", "85% brain damage should advance brain_damage to Critical stage (got [bd.stage])")

// --- chain: respiratory --------------------------------------------------

/datum/unit_test/medical_chain_respiratory

/datum/unit_test/medical_chain_respiratory/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/organ/external/chest = H.get_organ(BP_TORSO)

	// pulmonary_contusion spawns on blunt chest ≥10 @ 40%
	var/saw_pc = FALSE
	for(var/i in 1 to 40)
		chest.check_damage_cascades(BRUISE, 15)
		for(var/datum/affliction/c in chest.afflictions_here())
			if(istype(c, /datum/affliction/pulmonary_contusion))
				saw_pc = TRUE
				break
		if(saw_pc)
			break
	TEST_ASSERT(saw_pc, "blunt chest didn't spawn pulmonary_contusion")

	// respiratory_failure is damage-emergent: drive lung damage past
	// 70% and the emergent system should spawn it.
	var/obj/item/organ/internal/lungs = H.organ_in(O_LUNGS)
	TEST_ASSERT_NOTNULL(lungs, "no lungs organ")
	test_set_organ_damage(lungs, lungs.max_damage * 0.75)
	H.check_emergent_conditions()
	var/saw_rf = FALSE
	for(var/datum/affliction/c in lungs.afflictions_here())
		if(istype(c, /datum/affliction/respiratory_failure))
			saw_rf = TRUE
			break
	TEST_ASSERT(saw_rf, "75% lung damage should spawn respiratory_failure via emergent system")

	// Confirm respiratory_failure causes hypoxia while present.
	var/datum/affliction/respiratory_failure/rf = H.body.find_affliction(/datum/affliction/respiratory_failure, lungs)
	if(rf)
		// Established failure: mild failure alone still oxygenates above the critical ratio.
		rf.set_severity(100)
		var/oxy_before = H.oxygen_debt()
		for(var/i in 1 to 5)
			rf.tick()
			H.body.physiology_tick(2)
		TEST_ASSERT(H.oxygen_debt() > oxy_before, "respiratory_failure should cause oxygen debt ([oxy_before] -> [H.oxygen_debt()])")

	// And when lungs heal back below threshold, the condition auto-cures.
	test_set_organ_damage(lungs, lungs.max_damage * 0.5)
	H.check_emergent_conditions()
	var/still_present = FALSE
	for(var/datum/affliction/c in lungs.afflictions_here())
		if(istype(c, /datum/affliction/respiratory_failure))
			still_present = TRUE
			break
	TEST_ASSERT(!still_present, "respiratory_failure should auto-cure when lung damage drops below threshold")

// --- limb: tendon_severed (mechanical: blocks affected arm) --------------

/datum/unit_test/medical_limb_tendon_severed_arm

/datum/unit_test/medical_limb_tendon_severed_arm/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/datum/affliction/tendon_severed/C = _spawn_affliction_on(H, BP_L_ARM, /datum/affliction/tendon_severed)
	TEST_ASSERT_NOTNULL(C, "tendon_severed didn't spawn")
	C.tick()
	TEST_ASSERT(H.action_blocked(ACTION_BLOCK_HOLD_LEFT), "tendon_severed on left arm should disable that hand")
	TEST_ASSERT(!H.action_blocked(ACTION_BLOCK_HOLD_RIGHT), "tendon_severed on left arm should NOT disable the right hand")

// --- limb: tendon_severed leg (mechanical: heavy slowdown) ---------------

/datum/unit_test/medical_limb_tendon_severed_leg

/datum/unit_test/medical_limb_tendon_severed_leg/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/datum/affliction/tendon_severed/C = _spawn_affliction_on(H, BP_L_LEG, /datum/affliction/tendon_severed)
	TEST_ASSERT_NOTNULL(C, "tendon_severed didn't spawn")
	C.tick()
	TEST_ASSERT(H.slowdown > 1.0, "tendon_severed on leg should slow movement ([H.slowdown])")

// --- mechanical: slowdown aggregates across conditions ------------------

/datum/unit_test/medical_mechanical_slowdown_aggregates

/datum/unit_test/medical_mechanical_slowdown_aggregates/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/base = H.slowdown
	TEST_ASSERT(abs(base - H.species.baseline_factor(STAT_SLOWDOWN)) < 0.001, "fresh mob should have only its species slowdown")

	// Affliction factors are authored at severity 100 and scale with it.
	var/datum/affliction/cellulitis = _spawn_affliction_on(H, BP_TORSO, /datum/affliction/cellulitis)  // slowdown 0.3
	cellulitis.set_severity(100)
	TEST_ASSERT(abs(H.slowdown - base - 0.3) < 0.01, "single cellulitis at full severity should give 0.3 slowdown (got [H.slowdown - base])")

	var/datum/affliction/sepsis = _spawn_affliction_on(H, BP_TORSO, /datum/affliction/sepsis)      // slowdown 0.6
	sepsis.set_severity(100)
	TEST_ASSERT(abs(H.slowdown - base - 0.9) < 0.01, "cellulitis + sepsis should give 0.9 slowdown (got [H.slowdown - base])")

	sepsis.set_severity(50)
	TEST_ASSERT(abs(H.slowdown - base - 0.6) < 0.01, "sepsis at half severity should give half its slowdown (got [H.slowdown - base])")

// --- mechanical: verb-block ----------------------------------------------

/datum/unit_test/medical_mechanical_verb_block

/datum/unit_test/medical_mechanical_verb_block/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(!H.action_blocked(ACTION_BLOCK_SURGERY), "fresh mob shouldn't have blocked actions")
	var/datum/affliction/hematoma = _spawn_affliction_on(H, BP_HEAD, /datum/affliction/subdural_hematoma)
	hematoma.set_severity(40)
	TEST_ASSERT(H.action_blocked(ACTION_BLOCK_SURGERY), "subdural_hematoma should block surgery")

// --- burn_shock staging --------------------------------------------------

/datum/unit_test/medical_burn_shock_stages

/datum/unit_test/medical_burn_shock_stages/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/datum/affliction/burn_shock/C = _spawn_affliction_on(H, BP_TORSO, /datum/affliction/burn_shock)
	TEST_ASSERT_NOTNULL(C, "burn_shock didn't spawn")

	// Stage 1: no burns. After one tick, stage should resolve to 1.
	C.tick()
	TEST_ASSERT_EQUAL(C.stage, "Stage 1", "fresh patient should be Stage 1 burn_shock (got [C.stage])")

	// Burn the four limbs (~80 total) to push to stage 2. Spread over
	// several limbs so no single part is destroyed.
	var/list/limb_zones = list(BP_L_ARM, BP_R_ARM, BP_L_LEG, BP_R_LEG)
	for(var/zone in limb_zones)
		H.injure(INJURY_BURN, 20, zone, flags = INJURE_IGNORE_RESISTANCE | INJURE_SILENT)
	var/total_burn = H.injury_load(INJURY_CATEGORY_THERMAL)
	TEST_ASSERT(total_burn >= 60 && total_burn < 120, "limb burns should total stage-2 range (got [total_burn])")
	C.tick()
	TEST_ASSERT_EQUAL(C.stage, "Stage 2", "[total_burn] total burn should be Stage 2 (got [C.stage])")

	// Burn the groin and torso too (~150 total) to push to stage 3.
	H.injure(INJURY_BURN, 35, BP_GROIN, flags = INJURE_IGNORE_RESISTANCE | INJURE_SILENT)
	H.injure(INJURY_BURN, 35, BP_TORSO, flags = INJURE_IGNORE_RESISTANCE | INJURE_SILENT)
	total_burn = H.injury_load(INJURY_CATEGORY_THERMAL)
	TEST_ASSERT(total_burn >= 120, "whole-body burns should total stage-3 range (got [total_burn])")
	C.tick()
	TEST_ASSERT_EQUAL(C.stage, "Stage 3", "[total_burn] total burn should be Stage 3 (got [C.stage])")

	// Stage 3's factor table slows the patient heavily.
	var/stage_slowdown = H.slowdown - H.species.baseline_factor(STAT_SLOWDOWN)
	TEST_ASSERT(stage_slowdown > 1.0, "stage 3 slowdown should be >1.0 (got [stage_slowdown])")

	// Treat every burned part except the torso (where burn_shock itself
	// sits, so zone-limited burn care leaves it alone) — back below 60.
	for(var/zone in limb_zones + BP_GROIN)
		H.mend(TREAT_BURN_CARE, 100, zone)
	total_burn = H.injury_load(INJURY_CATEGORY_THERMAL)
	TEST_ASSERT(total_burn < 60, "burn care should bring total burns under 60 (got [total_burn])")
	TEST_ASSERT(!QDELETED(C), "zone-limited burn care should not have touched the torso's burn_shock")
	C.tick()
	TEST_ASSERT_EQUAL(C.stage, "Stage 1", "after healing burns back to [total_burn], should be Stage 1 (got [C.stage])")

// --- bleed conditions drain blood ---------------------------------------

/datum/unit_test/medical_bleed_drains_blood

/datum/unit_test/medical_bleed_drains_blood/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT_NOTNULL(H.vessel, "test human has no blood vessel")
	var/start_blood = H.vessel.get_reagent_amount(REAGENT_ID_BLOOD)
	TEST_ASSERT(start_blood > 0, "test human should start with blood")

	// Active internal_hemorrhage at severity 50 should drain blood per
	// tick. Spawn, force severity, tick a handful of times, verify drop.
	var/datum/affliction/internal_hemorrhage/C = _spawn_affliction_on(H, BP_TORSO, /datum/affliction/internal_hemorrhage)
	TEST_ASSERT_NOTNULL(C, "internal_hemorrhage didn't spawn")
	C.set_severity(50)
	_tick_n(C, 10)
	var/blood_after = H.vessel.get_reagent_amount(REAGENT_ID_BLOOD)
	TEST_ASSERT(blood_after < start_blood, "internal_hemorrhage should have drained blood ([start_blood] -> [blood_after])")

// --- concussion self-heals ----------------------------------------------

/datum/unit_test/medical_concussion_self_heals

/datum/unit_test/medical_concussion_self_heals/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/datum/affliction/concussion/C = _spawn_affliction_on(H, BP_HEAD, /datum/affliction/concussion)
	TEST_ASSERT_NOTNULL(C, "concussion didn't spawn")
	var/start = C.severity
	TEST_ASSERT(start > 0, "concussion should start with positive severity (New override)")
	// progression_rate = -0.15 → severity drifts down without
	// intervention. After many ticks the condition should be cured.
	for(var/i in 1 to 1000)
		if(QDELETED(C) || !(C in H.get_afflictions()))
			break
		C.tick()
	var/still_present = FALSE
	for(var/datum/affliction/c in H.get_afflictions())
		if(istype(c, /datum/affliction/concussion))
			still_present = TRUE
			break
	TEST_ASSERT(!still_present, "concussion should have self-cleared after 1000 ticks of negative progression")

// --- examine surface ----------------------------------------------------

/datum/unit_test/medical_examine_lists_visible_symptoms

/datum/unit_test/medical_examine_lists_visible_symptoms/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	// Without conditions, the glance diagnosis has no examine lines.
	var/list/empty = H.diagnose(/datum/diagnostic_profile/glance).examine_lines()
	TEST_ASSERT_EQUAL(length(empty), 0, "no conditions = no visible-symptom lines (got [length(empty)])")

	// Spawn lacerated_artery and force-roll bleeding_visible into the
	// active symptom set so examine should report it.
	var/datum/affliction/lacerated_artery/C = _spawn_affliction_on(H, BP_L_ARM, /datum/affliction/lacerated_artery)
	C.set_severity(80)
	C.tick()  // rolls symptoms
	// Force bleeding_visible if RNG didn't pick it (typepaths: singletons).
	if(!(/datum/affliction_symptom/bleeding_visible in C.active_symptoms))
		C.add_active_symptoms(/datum/affliction_symptom/bleeding_visible)
	var/list/lines = H.diagnose(/datum/diagnostic_profile/glance).examine_lines()
	TEST_ASSERT(length(lines) > 0, "examine helper should return at least one visible-symptom line")
	var/found_bleeding = FALSE
	for(var/line in lines)
		if(findtext(line, "bleeding"))
			found_bleeding = TRUE
			break
	TEST_ASSERT(found_bleeding, "examine helper should report bleeding when bleeding_visible is active")
	own_turf_contents(get_turf(H)) // the bleeding artery drips blood


// --- vital reading jitter ----------------------------------------------

/datum/unit_test/medical_vital_readings_jitter

/datum/unit_test/medical_vital_readings_jitter/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	// Take many pulse readings; expect not every value to be identical.
	var/list/readings = list()
	for(var/i in 1 to 30)
		readings += H.get_pulse_reading_bpm()
	var/seen_difference = FALSE
	for(var/i in 2 to length(readings))
		if(readings[i] != readings[1])
			seen_difference = TRUE
			break
	TEST_ASSERT(seen_difference, "pulse readings should vary across 30 calls due to jitter (all returned [readings[1]])")


// --- severity-scaled mechanical effects --------------------------------

/datum/unit_test/medical_hypovolemic_shock_severity_bands

/datum/unit_test/medical_hypovolemic_shock_severity_bands/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/datum/affliction/hypovolemic_shock/C = _spawn_affliction_on(H, BP_TORSO, /datum/affliction/hypovolemic_shock)
	TEST_ASSERT_NOTNULL(C, "hypovolemic_shock didn't spawn")

	// Stage 1 (mild): severity 20 → small slowdown.
	C.set_severity(20)
	C.tick()
	var/slow_mild = H.slowdown
	// Stage 2 (moderate): severity 40 → bigger slowdown.
	C.set_severity(40)
	C.tick()
	var/slow_moderate = H.slowdown
	// Stage 3 (severe): severity 80 → heavy slowdown.
	C.set_severity(80)
	C.tick()
	var/slow_severe = H.slowdown

	TEST_ASSERT(slow_mild < slow_moderate, "mild slowdown ([slow_mild]) should be less than moderate ([slow_moderate])")
	TEST_ASSERT(slow_moderate < slow_severe, "moderate slowdown ([slow_moderate]) should be less than severe ([slow_severe])")


// --- fever push (real body temperature) --------------------------------

/datum/unit_test/medical_cellulitis_pushes_temperature

/datum/unit_test/medical_cellulitis_pushes_temperature/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/datum/affliction/cellulitis/C = _spawn_affliction_on(H, BP_TORSO, /datum/affliction/cellulitis)
	TEST_ASSERT_NOTNULL(C, "cellulitis didn't spawn")
	C.set_severity(80)

	// C16: the fever is a raised thermoregulation set point (STAT_TEMPERATURE); thermoregulation
	// then walks the real body temperature toward it. The affliction never writes it directly.
	var/base = H.species.body_temperature
	for(var/i in 1 to 10)
		C.tick()
	TEST_ASSERT(H.thermal_setpoint() > base + 1, "cellulitis at high severity should raise the temperature set point ([base] -> [H.thermal_setpoint()])")


// --- contraindicated reagent worsens severity --------------------------

/datum/unit_test/medical_contraindicated_reagent_worsens

/datum/unit_test/medical_contraindicated_reagent_worsens/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/datum/affliction/internal_hemorrhage/C = _spawn_affliction_on(H, BP_TORSO, /datum/affliction/internal_hemorrhage)
	C.set_severity(30)
	// Baseline progression: tick a few times without hyperzine, record severity rise.
	_tick_n(C, 3)
	var/no_hyper = C.severity
	// Reset, add hyperzine, tick again, compare.
	C.set_severity(30)
	H.bloodstr.add_reagent(REAGENT_ID_HYPERZINE, 30)
	_tick_n(C, 3)
	var/with_hyper = C.severity
	TEST_ASSERT(with_hyper > no_hyper, "hyperzine should worsen internal_hemorrhage progression (no=[no_hyper], with=[with_hyper])")


// --- emergent auto-cure round-trip --------------------------------------

/datum/unit_test/medical_emergent_auto_cures_when_organ_heals

/datum/unit_test/medical_emergent_auto_cures_when_organ_heals/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/organ/internal/lungs = H.organ_in(O_LUNGS)
	// Spawn respiratory_failure by damaging lungs past 70%.
	test_set_organ_damage(lungs, lungs.max_damage * 0.8)
	H.check_emergent_conditions()
	var/saw_rf = FALSE
	for(var/datum/affliction/c in lungs.afflictions_here())
		if(istype(c, /datum/affliction/respiratory_failure))
			saw_rf = TRUE
			break
	TEST_ASSERT(saw_rf, "respiratory_failure should appear at 80% lung damage")

	// Heal lungs back below threshold and re-check — it should auto-cure.
	test_set_organ_damage(lungs, lungs.max_damage * 0.3)
	H.check_emergent_conditions()
	var/still = FALSE
	for(var/datum/affliction/c in lungs.afflictions_here())
		if(istype(c, /datum/affliction/respiratory_failure))
			still = TRUE
			break
	TEST_ASSERT(!still, "respiratory_failure should auto-cure when lung damage drops below threshold")


// --- cause registry: every emergent condition has a producing cause ----

/datum/unit_test/medical_cause_registry_covers_emergents

/datum/unit_test/medical_cause_registry_covers_emergents/Run()
	affliction_triggers_registry()
	for(var/T in list(
		/datum/affliction/respiratory_failure,
		/datum/affliction/heart_damage,
		/datum/affliction/brain_damage,
		/datum/affliction/hepatic_failure,
		/datum/affliction/renal_failure,
		/datum/affliction/ischemic_vision_loss,
		/datum/affliction/acute_radiation,
	))
		var/list/producers = affliction_triggers_producing(T)
		TEST_ASSERT(length(producers) > 0, "[T] should have at least one cause producing it")


// --- categories: every condition declares one --------------------------

/datum/unit_test/medical_all_conditions_categorized

/datum/unit_test/medical_all_conditions_categorized/Run()
	for(var/T in GLOBAL_TABLE_GET(catalogued_affliction_types))
		var/datum/affliction/proto = proto_of(T)
		TEST_ASSERT(proto.category, "[T] missing category")
		TEST_ASSERT(proto.clinical_description, "[T] missing clinical_description")


// --- gut translocation: ischemia raises intestine germ_level -----------

/datum/unit_test/medical_gut_translocation_during_ischemia

/datum/unit_test/medical_gut_translocation_during_ischemia/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/organ/internal/intestine = H.organ_in(O_INTESTINE)
	TEST_ASSERT_NOTNULL(intestine, "no intestine")
	var/germ_before = intestine.germ_level
	// Push the oxygen debt well past the ischemia threshold.
	H.add_oxygen_debt(60, "unit test")
	for(var/i in 1 to 10)
		H.check_ischemic_damage()
	TEST_ASSERT(intestine.germ_level > germ_before, "sustained ischemia should raise intestine germ_level ([germ_before] -> [intestine.germ_level])")


// --- scenarios: every scenario applies cleanly -------------------------

/datum/unit_test/medical_scenarios_apply_cleanly

/datum/unit_test/medical_scenarios_apply_cleanly/Run()
	for(var/T in subtypesof(/datum/medical_scenario))
		var/datum/medical_scenario/S = proto_of(T)
		var/template_name = S.name
		var/template_description = S.description
		var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
		S.apply(H)
		// A scenario should leave at least one condition on each independent patient.
		var/list/conds = H.get_afflictions()
		conds = conds.Copy()
		TEST_ASSERT(length(conds) > 0, "[T] applied no conditions")
		var/list/original_severity = list()
		for(var/datum/affliction/A as anything in conds)
			original_severity[A] = A.severity
		var/mob/living/carbon/human/second = allocate(/mob/living/carbon/human)
		TEST_ASSERT_EQUAL(proto_of(T), S, "[T] must reuse the exact shared template")
		S.apply(second)
		var/list/second_conds = second.get_afflictions()
		TEST_ASSERT(length(second_conds) > 0, "[T] applied no conditions to its second patient")
		TEST_ASSERT_EQUAL(length(H.get_afflictions()), length(conds), "[T] must not change its first patient's condition count")
		for(var/datum/affliction/A as anything in conds)
			TEST_ASSERT(!QDELETED(A) && (A in H.get_afflictions()), "[T] must preserve each exact first-patient record")
			TEST_ASSERT_EQUAL(owner_of(A), H.body, "[T] must not move first-patient records to its second patient")
			TEST_ASSERT_EQUAL(A.severity, original_severity[A], "[T] must not alter first-patient severity")
		for(var/datum/affliction/A as anything in second_conds)
			TEST_ASSERT(!(A in conds), "[T] must construct independent second-patient records")
			TEST_ASSERT_EQUAL(owner_of(A), second.body, "[T] must keep second-patient records owned by that body")
		TEST_ASSERT_EQUAL(S.name, template_name, "[T] must preserve the shared template name")
		TEST_ASSERT_EQUAL(S.description, template_description, "[T] must preserve the shared template description")


// --- metric-driven conditions: radiation ------------------------------

/datum/unit_test/medical_metric_radiation_spawns

/datum/unit_test/medical_metric_radiation_spawns/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	// Push radiation past the moderate threshold (100). The collapsed
	// condition should appear at the highest matching tier — Moderate
	// at rad 150, since rad 300+ would be Severe.
	H.set_radiation(150)
	H.check_metric_conditions()
	var/obj/item/organ/internal/heart = H.organ_in(O_HEART)
	TEST_ASSERT_NOTNULL(heart, "no heart")
	var/datum/affliction/acute_radiation/ar
	for(var/datum/affliction/c in heart.afflictions_here())
		if(istype(c, /datum/affliction/acute_radiation))
			ar = c
			break
	TEST_ASSERT_NOTNULL(ar, "radiation 150 should spawn acute_radiation")
	TEST_ASSERT_EQUAL(ar.stage, "Moderate", "radiation 150 should select the Moderate stage (got [ar.stage])")

	// Drop back to safe, re-dispatch — should auto-cure.
	H.set_radiation(0)
	H.check_metric_conditions()
	var/still = FALSE
	for(var/datum/affliction/c in heart.afflictions_here())
		if(istype(c, /datum/affliction/acute_radiation))
			still = TRUE
			break
	TEST_ASSERT(!still, "acute_radiation should auto-cure when rad drops to 0")


// --- metric-driven conditions: temperature ----------------------------

/datum/unit_test/medical_metric_temperature_extremes

/datum/unit_test/medical_metric_temperature_extremes/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	// Drop body temperature way below normal.
	H.set_bodytemperature(BODYTEMP_NORMAL - 25) // 25K below 37°C
	H.check_metric_conditions()
	var/obj/item/organ/external/torso = H.get_organ(BP_TORSO)
	var/saw_hypo = FALSE
	for(var/datum/affliction/c in torso.afflictions_here())
		if(istype(c, /datum/affliction/hypothermia))
			saw_hypo = TRUE
			break
	TEST_ASSERT(saw_hypo, "cold body temperature should spawn hypothermia")

	// Now spike to overheated.
	H.set_bodytemperature(BODYTEMP_NORMAL + 10)
	H.check_metric_conditions()
	var/saw_heat = FALSE
	for(var/datum/affliction/c in torso.afflictions_here())
		if(istype(c, /datum/affliction/heatstroke))
			saw_heat = TRUE
			break
	TEST_ASSERT(saw_heat, "hot body temperature should spawn heatstroke")

/datum/unit_test/medical_unathi_spawn

/datum/unit_test/medical_unathi_spawn/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	H.body_temperature()
	H.set_species(SPECIES_UNATHI)
	TEST_ASSERT(abs(H.body_temperature() - T20C) < 0.01, "Unathi should start at their own baseline")
	H.check_metric_conditions()
	TEST_ASSERT(!(locate(/datum/affliction/heatstroke) in H.get_afflictions()), "healthy Unathi spawn with heatstroke")
	TEST_ASSERT_EQUAL(H.medical_heat_limit(), 320, "Unathi heat tolerance")
	TEST_ASSERT_EQUAL(H.medical_cold_limit(), 288.15, "Unathi cold tolerance")
	TEST_ASSERT(320 in H.body_heat_levels(), "heat watch omitted Unathi limit")
	H.set_bodytemperature(BODYTEMP_NORMAL)
	H.check_metric_conditions()
	TEST_ASSERT(!(locate(/datum/affliction/heatstroke) in H.get_afflictions()), "Unathi overheated at 37 C")
	H.set_bodytemperature(321)
	H.check_metric_conditions()
	TEST_ASSERT(locate(/datum/affliction/heatstroke) in H.get_afflictions(), "exposure should still trigger heatstroke")
	H.set_bodytemperature(287)
	H.check_metric_conditions()
	TEST_ASSERT(!(locate(/datum/affliction/heatstroke) in H.get_afflictions()), "heatstroke persisted after cooling")
	TEST_ASSERT(locate(/datum/affliction/hypothermia) in H.get_afflictions(), "Unathi cold exposure ignored")
	H.set_bodytemperature(T20C)
	H.check_metric_conditions()
	TEST_ASSERT(!(locate(/datum/affliction/hypothermia) in H.get_afflictions()), "hypothermia persisted after warming")

/datum/unit_test/medical_species_limits

/datum/unit_test/medical_species_limits/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	TEST_ASSERT(abs(H.medical_heat_limit() - (BODYTEMP_NORMAL + HEAT_EXPOSURE_KELVIN)) < 0.01, "human heat threshold changed")
	TEST_ASSERT(abs(H.medical_cold_limit() - (BODYTEMP_NORMAL - COLD_EXPOSURE_KELVIN)) < 0.01, "human cold threshold changed")
	H.set_species(SPECIES_TAJARAN)
	TEST_ASSERT_EQUAL(H.medical_heat_limit(), 295, "Tajaran heat tolerance")
	TEST_ASSERT_EQUAL(H.medical_cold_limit(), 215, "Tajaran cold tolerance")

/datum/unit_test/medical_symptom_privacy

/datum/unit_test/medical_symptom_privacy/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/datum/affliction/C = _spawn_affliction_on(H, BP_L_ARM, /datum/affliction/lacerated_artery)
	C.add_active_symptoms(/datum/affliction_symptom/dizziness)
	C.add_active_symptoms(/datum/affliction_symptom/headache)
	C.add_active_symptoms(/datum/affliction_symptom/bleeding_visible)
	var/self_text = jointext(H.examine_diagnosis_lines(H), " ")
	TEST_ASSERT(findtext(self_text, "dizziness") && findtext(self_text, "a headache") && !findtext(self_text, "optional"), "symptoms should be factual")
	var/public_text = jointext(H.examine_diagnosis_lines(), " ")
	TEST_ASSERT(findtext(public_text, "You notice") && !findtext(public_text, "Signs:"), "visible signs should read naturally")
	TEST_ASSERT(!findtext(jointext(H.examine_diagnosis_lines(), " "), "dizziness"), "observer saw private symptom")

/datum/unit_test/medical_part_exam

/datum/unit_test/medical_part_exam/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/mob/living/carbon/human/V = allocate(/mob/living/carbon/human)
	var/datum/affliction/C = _spawn_affliction_on(H, BP_L_ARM, /datum/affliction/lacerated_artery)
	C.add_active_symptoms(/datum/affliction_symptom/localised_inflammation)
	C.add_active_symptoms(/datum/affliction_symptom/headache)
	TEST_ASSERT(findtext(jointext(H.part_exam_lines(V, BP_L_ARM, "examine_part"), " "), "swelling"), "missing local finding")
	TEST_ASSERT(!findtext(jointext(H.part_exam_lines(V, BP_R_ARM, "examine_part"), " "), "swelling"), "wrong limb")
	TEST_ASSERT(!findtext(jointext(H.examine_diagnosis_lines(V), " "), "swelling"), "close finding leaked into glance")
	TEST_ASSERT(findtext(jointext(H.part_exam_lines(V, BP_L_ARM, "palpate_part"), " "), "warm"), "missing touch finding")
	TEST_ASSERT(!findtext(jointext(H.part_exam_lines(V, BP_HEAD, "examine_part"), " "), "headache"), "private symptom leaked")
	TEST_ASSERT(findtext(jointext(H.part_exam_lines(H, BP_HEAD, "examine_part"), " "), "headache"), "missing self finding")
	C.add_active_symptoms(/datum/affliction_symptom/pupillary_asymmetry)
	TEST_ASSERT(!findtext(jointext(H.part_exam_lines(V, O_EYES, "examine_part"), " "), "unequal pupils"), "pupil size requires a close check")
	TEST_ASSERT(findtext(jointext(H.part_exam_lines(V, O_EYES, "check_pupils"), " "), "unequal pupils"), "missing pupil finding")
	var/datum/affliction/I = _spawn_affliction_on(H, BP_TORSO, /datum/affliction/wound_infection)
	I.set_severity(80)
	TEST_ASSERT(findtext(jointext(H.part_exam_lines(V, BP_TORSO, "examine_part"), " "), "spreading"), "missing wound finding")
	var/obj/item/clothing/under/color/black/U = allocate(/obj/item/clothing/under/color/black, get_turf(H))
	TEST_ASSERT(H.equip_to_slot_if_possible(U, SLOT_ID_UNIFORM, quiet = TRUE), "equip uniform")
	TEST_ASSERT(!findtext(jointext(H.part_exam_lines(V, BP_TORSO, "examine_part"), " "), "spreading"), "covered wound leaked")

/datum/unit_test/medical_bedside

/datum/unit_test/medical_bedside/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/mob/living/carbon/human/V = allocate(/mob/living/carbon/human)
	var/datum/affliction/C = _spawn_affliction_on(H, BP_L_ARM, /datum/affliction/lacerated_artery)
	C.add_active_symptoms(/datum/affliction_symptom/bone_crepitus)
	C.add_active_symptoms(/datum/affliction_symptom/absent_reflex)
	C.add_active_symptoms(/datum/affliction_symptom/diminished_breath_sounds)
	C.add_active_symptoms(/datum/affliction_symptom/abdominal_tenderness)
	TEST_ASSERT(findtext(jointext(H.part_exam_lines(V, BP_L_ARM, "palpate_part"), " "), "grating"), "missing tactile finding")
	TEST_ASSERT(!findtext(jointext(H.part_exam_lines(V, BP_L_ARM, "examine_part"), " "), "grating"), "touch leaked to sight")
	TEST_ASSERT(findtext(jointext(H.part_exam_lines(V, BP_L_ARM, "check_reflex"), " "), "no visible response"), "missing reflex result")
	TEST_ASSERT(!findtext(jointext(H.part_exam_lines(V, BP_R_ARM, "check_reflex"), " "), "no visible response"), "wrong reflex side")
	TEST_ASSERT(findtext(jointext(H.part_exam_lines(V, BP_TORSO, "listen_chest"), " "), "quieter"), "missing breath result")
	TEST_ASSERT(!findtext(jointext(H.part_exam_lines(V, BP_GROIN, "palpate_part"), " "), "tender"), "examiner inferred subjective tenderness")
	TEST_ASSERT(findtext(jointext(H.part_exam_lines(H, BP_GROIN, "palpate_part"), " "), "tender"), "missing patient feedback")
	C.add_active_symptoms(/datum/affliction_symptom/numbness_arm)
	for(var/i in 1 to 3)
		C.set_severity(i == 1 ? 10 : (i == 2 ? 25 : 50))
		var/list/bands = H.symptom_hud_bands()
		TEST_ASSERT_EQUAL(bands[BP_L_ARM], i + 2, "symptom color step")
		TEST_ASSERT_NULL(bands[BP_R_ARM], "unaffected arm colored")
	TEST_ASSERT(H.body.admit_medical_notice("gasp"), "initial notice")
	TEST_ASSERT(!H.body.admit_medical_notice("cough"), "overlapping routine notices")
	TEST_ASSERT(H.body.admit_medical_notice("collapse", TRUE), "urgent escalation")
	TEST_ASSERT(!H.body.admit_medical_notice("collapse", TRUE), "duplicate escalation")
	TEST_ASSERT(V.body.admit_medical_notice("gasp"), "different patient suppressed")

/datum/unit_test/medical_technical_exam

/datum/unit_test/medical_technical_exam/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/mob/living/carbon/human/V = allocate(/mob/living/carbon/human)
	var/obj/item/robotanalyzer/tool = allocate(/obj/item/robotanalyzer)
	var/obj/item/organ/external/arm = H.get_organ(BP_L_ARM)
	arm.robotize()
	TEST_ASSERT_EQUAL(H.exam_biology(BP_L_ARM), BIOLOGY_SYNTHETIC, "prosthesis")
	TEST_ASSERT_EQUAL(H.exam_biology(BP_R_ARM), BIOLOGY_ORGANIC, "natural side")
	TEST_ASSERT_EQUAL(tool.exam_profile(H), /datum/diagnostic_profile/robot_analyzer, "mechanical bus")
	var/datum/affliction/F = H.body.afflict(/datum/affliction/synthetic/actuator_misalignment, arm, 45)
	TEST_ASSERT_NOTNULL(F, "prosthesis must accept a local fault")
	F.add_active_symptoms(/datum/affliction_symptom/synthetic/servo_grind)
	F.add_active_symptoms(/datum/affliction_symptom/synthetic/calibration_offset)
	TEST_ASSERT(findtext(jointext(H.part_exam_lines(V, BP_L_ARM, "listen_part"), " "), "servo grinds"), "lost audio")
	TEST_ASSERT(findtext(jointext(H.part_exam_lines(V, BP_L_ARM, "palpate_part"), " "), "vibration"), "lost tactile clue")
	TEST_ASSERT(findtext(jointext(H.part_exam_lines(V, BP_L_ARM, "test_response"), " "), "starting position"), "response")
	TEST_ASSERT(!findtext(jointext(H.part_exam_lines(V, BP_L_ARM, "examine_part"), " "), "calibration"), "scanner leaked")
	TEST_ASSERT(!findtext(jointext(H.part_exam_lines(V, BP_R_ARM, "palpate_part"), " "), "vibration"), "fault crossed sides")
	TEST_ASSERT(findtext(H.medical_sensations(BP_L_ARM), "grinding feedback"), "private feedback missing")
	var/list/bands = H.symptom_hud_bands()
	TEST_ASSERT_EQUAL(bands[BP_L_ARM], 4, "robotic limb alert")
	var/datum/diagnosis/D = H.diagnose(tool.exam_profile(H))
	TEST_ASSERT(findtext(D.render_chat(), "calibration offset"), "missing analyzer finding")
	spent(D, H)
	var/obj/item/organ/external/leg = H.get_organ(BP_R_LEG)
	leg.set_robotic(ORGAN_NANOFORM)
	TEST_ASSERT_EQUAL(tool.exam_profile(H), /datum/diagnostic_profile/nanite, "mixed swarm telemetry")
	var/mob/living/carbon/human/N = allocate(/mob/living/carbon/human/protean)
	var/datum/affliction/S = N.body.afflict(/datum/affliction/nanite/cohesion_loss, null, 60)
	TEST_ASSERT_NOTNULL(S, "swarm cohesion")
	S.add_active_symptoms(/datum/affliction_symptom/nanite/sloughing)
	S.add_active_symptoms(/datum/affliction_symptom/nanite/bond_density_low)
	S.add_active_symptoms(/datum/affliction_symptom/nanite/cohesion_warning)
	TEST_ASSERT(findtext(jointext(N.part_exam_lines(V, BP_R_ARM, "test_response"), " "), "indentation"), "systemic cohesion")
	TEST_ASSERT(findtext(jointext(N.part_exam_lines(V, BP_L_LEG, "listen_part"), " "), "rustle"), "swarm sound")
	TEST_ASSERT(findtext(N.medical_sensations(BP_R_ARM), "slipping"), "missing swarm sensation")
	D = N.diagnose(tool.exam_profile(N))
	TEST_ASSERT(findtext(D.render_chat(), "bond density"), "missing telemetry")
	spent(D, N)

/datum/unit_test/medical_signal_pass

/datum/unit_test/medical_signal_pass/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/datum/affliction/C = _spawn_affliction_on(H, BP_L_ARM, /datum/affliction/lacerated_artery)
	C.set_severity(19)
	C.set_active_symptoms(list(/datum/affliction_symptom/headache, /datum/affliction_symptom/headache))
	var/list/bands = H.symptom_hud_bands()
	TEST_ASSERT_EQUAL(bands[BP_HEAD], 3, "duplicate headache should count once")
	C.add_active_symptoms(/datum/affliction_symptom/dizziness)
	bands = H.symptom_hud_bands()
	TEST_ASSERT_EQUAL(bands[BP_HEAD], 4, "two distinct head symptoms should escalate")
	TEST_ASSERT_NULL(bands["effect"], "minor symptoms should not obscure the screen")
	C.set_severity(50)
	bands = H.symptom_hud_bands()
	TEST_ASSERT_EQUAL(bands[BP_HEAD], 5, "severe symptoms")
	TEST_ASSERT_EQUAL(bands["effect"], "haze", "dizziness feedback")
	C.set_active_symptoms(list(/datum/affliction_symptom/tainted_blood))
	TEST_ASSERT(!findtext(H.medical_sensations(), "tainted blood"), "private cue exposed diagnosis")
	C.set_active_symptoms(null)
	TEST_ASSERT_NULL(H.symptom_hud_bands(), "resolved symptoms")
	var/datum/diagnostic_profile/basic = diagnostic_profile(/datum/diagnostic_profile/health_analyzer)
	var/datum/diagnostic_profile/advanced = diagnostic_profile(/datum/diagnostic_profile/health_analyzer/advanced)
	var/datum/diagnostic_profile/lab = diagnostic_profile(/datum/diagnostic_profile/body_scanner)
	var/datum/affliction_symptom/S = affliction_symptom(/datum/affliction_symptom/tainted_blood)
	TEST_ASSERT(!S.is_scanner_visible(advanced) && S.is_scanner_visible(lab), "blood finding requires lab sensors")
	S = affliction_symptom(/datum/affliction_symptom/lesion_finding/contusion)
	TEST_ASSERT(!S.is_scanner_visible(basic) && S.is_scanner_visible(advanced), "internal finding requires imaging")
	S = affliction_symptom(/datum/affliction_symptom/rhythm_finding/vf)
	TEST_ASSERT(!S.is_scanner_visible(basic) && S.is_scanner_visible(advanced), "ECG finding needs rhythm support")
	var/mob/living/carbon/human/V = allocate(/mob/living/carbon/human)
	H.get_organ(BP_R_ARM).set_robotic(ORGAN_ROBOT)
	H.set_status_flags(H.status_flags | FAKEDEATH)
	TEST_ASSERT(findtext(jointext(H.part_exam_lines(V, BP_R_ARM, "listen_part"), " "), "no activity"), "silent actuator")
	TEST_ASSERT(findtext(jointext(H.part_exam_lines(V, BP_TORSO, "listen_chest"), " "), "no breath"), "absent breathing")
	TEST_ASSERT(findtext(jointext(H.part_exam_lines(V, BP_L_ARM, "check_reflex"), " "), "no visible response"), "absent reflex")

/datum/unit_test/medical_shared_instruments

/datum/unit_test/medical_shared_instruments/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/mob/living/carbon/human/V = allocate(/mob/living/carbon/human)
	var/datum/affliction/C = _spawn_affliction_on(H, BP_L_ARM, /datum/affliction/lacerated_artery)
	C.set_active_symptoms(list(/datum/affliction_symptom/pupillary_asymmetry, /datum/affliction_symptom/diminished_breath_sounds, /datum/affliction_symptom/wet_cough, /datum/affliction_symptom/nausea, /datum/affliction_symptom/tainted_blood))
	var/listening = jointext(H.part_exam_lines(V, BP_TORSO, "listen_chest"), " ")
	var/scope = jointext(H.stethoscope_observations(BP_TORSO), " ")
	TEST_ASSERT(findtext(listening, "quieter") && !findtext(listening, "one side"), "unaided precision")
	TEST_ASSERT(findtext(scope, "one side") && findtext(scope, "rattle") && !findtext(scope, "nausea"), "scope detail and privacy")
	H.reagents.add_reagent(REAGENT_ID_OXYCODONE, 2)
	var/list/traces = diagnostic_reagents(H.reagents, SCANNABLE_UNSCANNABLE)
	TEST_ASSERT(length(traces), "scanner detects blood chemistry")
	var/list/redacted = diagnostic_reagents(H.reagents, -1, FALSE, TRUE)
	var/list/hidden = redacted[1]
	TEST_ASSERT(hidden["unknown"] && !hidden["name"] && !hidden["amount"], "unknown reagent identity and dose leaked")
	var/eyes = jointext(H.part_exam_lines(V, O_EYES, "check_pupils"), " ")
	var/light = jointext(H.pupil_observations(TRUE), " ")
	TEST_ASSERT(findtext(eyes, "pinpoint") && findtext(light, "pinpoint") && findtext(light, "unequal pupils"), "shared size and asymmetry")
	TEST_ASSERT(!findtext(eyes, "constriction") && findtext(light, "constriction"), "light response requires light")
	var/obj/item/reagent_containers/syringe/syringe = allocate(/obj/item/reagent_containers/syringe, run_loc_floor_bottom_left)
	var/datum/reagent/blood/B = H.take_blood(syringe, 5)
	TEST_ASSERT_NOTNULL(B, "draw blood for lab")
	var/sample = B.data["lab_findings"]
	TEST_ASSERT(findtext(sample, "unidentified material") && !findtext(sample, "pupil"), "sample must expose only laboratory signs")
	C.set_active_symptoms(null)
	TEST_ASSERT(!H.body.blood_sample_findings(), "fresh sample after recovery")
	var/obj/item/mass_spectrometer/device = allocate(/obj/item/mass_spectrometer)
	var/report = device.sample_report(params2list(B.data["trace_chem"]), B.data["lab_findings"])
	TEST_ASSERT(findtext(report, "unidentified material"), "sample must retain findings after recovery")
	var/obj/machinery/medical_kiosk/kiosk = allocate(/obj/machinery/medical_kiosk)
	var/kiosk_report = kiosk.medical_scan(V)
	TEST_ASSERT(length(kiosk_report) && !findtext(kiosk_report, "dislocation"), "a fixed joint is not a dislocated limb")
	TEST_ASSERT(!findtext(jointext(V.part_exam_lines(H, BP_TORSO, "palpate_part"), " "), "out of place"), "fixed chest joint")
	var/datum/diagnosis/hud_scan = V.diagnose(/datum/diagnostic_profile/medical_hud)
	TEST_ASSERT_NOTNULL(hud_scan.heart_rate, "HUD pulse")
	TEST_ASSERT_NULL(hud_scan.oxygenation, "HUD cannot supply oximetry")
	spent(hud_scan, V)
	var/datum/diagnosis/D = H.diagnose(/datum/diagnostic_profile/vitals_monitor)
	TEST_ASSERT_EQUAL(D.temperature, H.get_temperature_reading_c(), "thermometer")
	TEST_ASSERT_EQUAL(D.oxygenation, H.get_o2_sat_reading(), "oximetry")
	TEST_ASSERT_EQUAL(D.respiratory_rate, H.get_respiratory_rate(), "respiration")
	TEST_ASSERT_EQUAL(D.heart_rate, text2num(H.get_pulse(GETPULSE_TOOL)), "pulse")
	spent(D, H)
	H.set_status_flags(H.status_flags | FAKEDEATH)
	TEST_ASSERT_EQUAL(H.get_pulse_reading_bpm(), 0, "false death pulse")
	TEST_ASSERT_NULL(H.get_bp_reading(), "false death pressure")
	TEST_ASSERT(findtext(jointext(H.pupil_observations(TRUE), " "), "do not react"), "false death pupils")
	TEST_ASSERT(!findtext(jointext(H.stethoscope_observations(BP_TORSO), " "), "bpm"), "no heartbeat")
