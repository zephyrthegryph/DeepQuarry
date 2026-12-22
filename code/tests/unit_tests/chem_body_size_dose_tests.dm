// The body dose (/datum/reagent/proc/body_dose_factor(), applied once in on_mob_life()): the effect of a dose is CHEM_REFERENCE_BLOOD over the
// body's blood capacity (blood_capacity(): species blood_volume times the character's scale), clamped to CHEM_DOSE_FACTOR_MIN..MAX; the units
// that leave the holder do not change. A scale change keeps the share of blood the body had (rescale_vessel()).

#define CHEM_SIZE_PROBE_ID "chem_size_probe"

/// A reagent with no size clause of its own: it records what its blood effect received.
/datum/reagent/chem_size_probe
	name = "chem size probe"
	id = CHEM_SIZE_PROBE_ID
	description = "Records the dose its effect felt."
	var/tmp/felt_removed //: num|null
	var/tmp/felt_total //: num|null
	var/tmp/felt_factor //: num|null

/datum/reagent/chem_size_probe/affect_blood(mob/living/carbon/M, alien as num, removed as num)
	felt_removed = removed
	felt_total = felt_dose()
	felt_factor = dose_factor

/// A human of `species` (null: human) at `scale`, for the dose tests.
/datum/unit_test/proc/chem_dose_body(species as text, scale as num) as /mob/living/carbon/human
	var/mob/living/carbon/human/H = species ? allocate(/mob/living/carbon/human, run_loc_floor_bottom_left, species) : allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	H.resize(scale, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	return H

/// The design's table: species and scale give the blood capacity, the capacity gives the factor.
/datum/unit_test/chem_blood_dose_factor_table

/datum/unit_test/chem_blood_dose_factor_table/Run()
	var/datum/reagent/R = new /datum/reagent/chem_size_probe()
	// species, scale, expected factor, case
	var/list/cases = list(
		list(null, 1, 1, "human at scale 1"),
		list(SPECIES_TESHARI, 1, 1.4, "Teshari at scale 1"),
		list(SPECIES_UNATHI, 1, 560 / 840, "Unathi at scale 1"),
		list(null, 0.5, 1.5, "human at 0.5 (raw 2.0, clamped)"),
		list(null, 2, 0.5, "human at 2"),
		list(null, 0.75, 560 / 420, "human at 0.75"),
		list(SPECIES_TESHARI, 0.25, 1.5, "Teshari at 0.25 (raw 5.6, clamped)"),
	)
	for(var/list/C in cases)
		var/mob/living/carbon/human/H = chem_dose_body(C[1], C[2])
		var/factor = R.body_dose_factor(H)
		TEST_ASSERT(within_epsilon(factor, C[3]), "[C[4]] is dosed x[C[3]], got [factor] (capacity [H.blood_capacity()])")
	// Bleeding does not strengthen medicine: the factor reads capacity, never the blood the body has now.
	var/mob/living/carbon/human/bled = chem_dose_body(null, 1)
	bled.vessel.remove_reagent(REAGENT_ID_BLOOD, bled.blood_capacity() * 0.5)
	TEST_ASSERT(within_epsilon(R.body_dose_factor(bled), 1), "a human at half blood is still dosed x1, got [R.body_dose_factor(bled)]")

/// A species without blood (a Protean: blood_volume 0) has no blood capacity and is dosed x1 at any scale.
/datum/unit_test/chem_blood_dose_no_blood_species

/datum/unit_test/chem_blood_dose_no_blood_species/Run()
	var/datum/reagent/R = new /datum/reagent/chem_size_probe()
	var/mob/living/carbon/human/H = chem_dose_body(SPECIES_PROTEAN, 0.5)
	TEST_ASSERT_EQUAL(H.blood_capacity(), 0, "a Protean has no blood capacity")
	TEST_ASSERT(within_epsilon(R.body_dose_factor(H), 1), "a body with no blood capacity is dosed x1, got [R.body_dose_factor(H)]")

/// A scale change keeps the share of blood: down and up, after a blood loss, the vessel's maximum and the other reagents in it follow.
/datum/unit_test/chem_blood_capacity_resize_keeps_fraction

/datum/unit_test/chem_blood_capacity_resize_keeps_fraction/Run()
	var/mob/living/carbon/human/H = chem_dose_body(null, 1)
	TEST_ASSERT_NOTNULL(H.vessel, "the human has a vessel")
	TEST_ASSERT(within_epsilon(H.blood_capacity(), 560), "a human at scale 1 holds 560, got [H.blood_capacity()]")
	TEST_ASSERT(within_epsilon(H.vessel.get_reagent_amount(REAGENT_ID_BLOOD), 560), "a fresh human is full")
	H.vessel.remove_reagent(REAGENT_ID_BLOOD, 112) // 80%
	H.vessel.add_reagent(REAGENT_ID_IRON, 10) // another reagent carried in the vessel scales with the blood
	var/blood_full = H.vessel.get_reagent_amount(REAGENT_ID_BLOOD)
	var/iron_full = H.vessel.get_reagent_amount(REAGENT_ID_IRON)
	H.resize(0.5, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	TEST_ASSERT(within_epsilon(H.blood_capacity(), 280), "a human at 0.5 holds 280, got [H.blood_capacity()]")
	TEST_ASSERT(within_epsilon(H.vessel.maximum_volume, 280), "the vessel holds the new capacity, got [H.vessel.maximum_volume]")
	TEST_ASSERT(within_epsilon(H.vessel.get_reagent_amount(REAGENT_ID_BLOOD) / H.blood_capacity(), 0.8), "shrinking keeps 80% of the blood, got [H.vessel.get_reagent_amount(REAGENT_ID_BLOOD)] of [H.blood_capacity()]")
	TEST_ASSERT(within_epsilon(H.vessel.get_reagent_amount(REAGENT_ID_IRON), iron_full * 0.5), "the other reagent in the vessel halves too, got [H.vessel.get_reagent_amount(REAGENT_ID_IRON)]")
	H.resize(2, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	TEST_ASSERT(within_epsilon(H.vessel.maximum_volume, 1120), "the vessel holds 1120 at scale 2, got [H.vessel.maximum_volume]")
	TEST_ASSERT(within_epsilon(H.vessel.get_reagent_amount(REAGENT_ID_BLOOD), blood_full * 2), "growing keeps 80% of the blood, got [H.vessel.get_reagent_amount(REAGENT_ID_BLOOD)] of [H.blood_capacity()]")
	TEST_ASSERT(within_epsilon(H.vessel.get_reagent_amount(REAGENT_ID_IRON), iron_full * 2), "the other reagent doubles too, got [H.vessel.get_reagent_amount(REAGENT_ID_IRON)]")
	H.resize(1, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	TEST_ASSERT(within_epsilon(H.vessel.get_reagent_amount(REAGENT_ID_BLOOD), blood_full), "back at scale 1 the blood is what it was, got [H.vessel.get_reagent_amount(REAGENT_ID_BLOOD)]")

/// The blood-loss thresholds are shares of capacity: a 0.5-scale human turns pale below 85% of its own 280 and collapses below 40%, not of 560.
/datum/unit_test/chem_blood_capacity_thresholds_at_half_scale

/datum/unit_test/chem_blood_capacity_thresholds_at_half_scale/Run()
	var/mob/living/carbon/human/H = chem_dose_body(null, 0.5)
	var/capacity = H.blood_capacity()
	var/safe = H.species.blood_level_safe
	var/fatal = H.species.blood_level_fatal
	// At 90% of a 280 capacity (252, which is under 85% of 560): not pale.
	H.vessel.remove_reagent(REAGENT_ID_BLOOD, capacity * 0.1)
	H.blood_advance(1)
	TEST_ASSERT(!STATE_GET(H, human_misc, pale), "a half-scale body at 90% of its blood is not pale")
	TEST_ASSERT(!H.has_status(STAT_PARALYZED), "a half-scale body at 90% of its blood does not collapse")
	// Just under the safe share: pale, not collapsed.
	H.vessel.remove_reagent(REAGENT_ID_BLOOD, H.vessel.get_reagent_amount(REAGENT_ID_BLOOD) - capacity * (safe - 0.02))
	H.blood_advance(1)
	TEST_ASSERT(STATE_GET(H, human_misc, pale), "a half-scale body under [safe * 100]% of its blood is pale")
	TEST_ASSERT(!H.has_status(STAT_PARALYZED), "a half-scale body above [fatal * 100]% of its blood does not collapse")
	// Just under the fatal share: collapses.
	H.vessel.remove_reagent(REAGENT_ID_BLOOD, H.vessel.get_reagent_amount(REAGENT_ID_BLOOD) - capacity * (fatal - 0.02))
	H.blood_advance(1)
	TEST_ASSERT(H.has_status(STAT_PARALYZED), "a half-scale body under [fatal * 100]% of its blood collapses")

/// A scanner reads blood against capacity: a small body at full blood reads 100%.
/datum/unit_test/chem_blood_capacity_scanner_full_small_body

/datum/unit_test/chem_blood_capacity_scanner_full_small_body/Run()
	var/mob/living/carbon/human/H = chem_dose_body(null, 0.25)
	TEST_ASSERT(within_epsilon(H.blood_capacity(), 140), "a human at 0.25 holds 140, got [H.blood_capacity()]")
	var/datum/diagnosis/D = H.diagnose(/datum/diagnostic_profile/body_scanner)
	TEST_ASSERT_NOTNULL(D, "the body scanner reads the body")
	TEST_ASSERT_EQUAL(D.blood_percent, 100, "a quarter-scale body at full blood reads 100%")
	qdel(D)
	var/list/bp = H.get_bp_reading()
	TEST_ASSERT_NOTNULL(bp, "the body has a blood pressure")
	TEST_ASSERT(bp[1] > 100, "a full quarter-scale body is not in shock, systolic [bp[1]]")

/// Fixed-amount blood interactions on a quarter-scale body (capacity 140): a draw, a transfusion past full, bleeding to the floor: no runtime,
/// never a negative volume, never over the capacity.
/datum/unit_test/chem_blood_capacity_fixed_amounts_small_body

/datum/unit_test/chem_blood_capacity_fixed_amounts_small_body/Run()
	var/mob/living/carbon/human/H = chem_dose_body(null, 0.25)
	var/mob/living/carbon/human/donor = chem_dose_body(null, 1)
	var/obj/item/reagent_containers/syringe/S = allocate(/obj/item/reagent_containers/syringe, run_loc_floor_bottom_left)
	TEST_ASSERT_NOTNULL(H.take_blood(S, 15), "a syringe draw from a quarter-scale body works")
	TEST_ASSERT(within_epsilon(H.vessel.get_reagent_amount(REAGENT_ID_BLOOD), 125), "the draw takes 15 of 140, left [H.vessel.get_reagent_amount(REAGENT_ID_BLOOD)]")
	var/obj/item/reagent_containers/blood/bag = allocate(/obj/item/reagent_containers/blood, run_loc_floor_bottom_left)
	var/datum/reagent/blood/B = donor.take_blood(bag, 200)
	TEST_ASSERT_NOTNULL(B, "the donor gives 200 units")
	H.inject_blood(B, 200)
	TEST_ASSERT(H.vessel.total_volume <= H.blood_capacity() + 0.01, "a transfusion past full stops at the capacity, got [H.vessel.total_volume] of [H.blood_capacity()]")
	for(var/i in 1 to 100)
		H.remove_blood(5)
	TEST_ASSERT(H.vessel.get_reagent_amount(REAGENT_ID_BLOOD) >= 0, "bleeding never leaves a negative volume, got [H.vessel.get_reagent_amount(REAGENT_ID_BLOOD)]")

/// Through the real metabolism: the effect of a reagent with no size clause scales by the factor, the units leaving the holder do not.
/datum/unit_test/chem_body_size_dose_metabolism

/datum/unit_test/chem_body_size_dose_metabolism/Run()
	var/mob/living/carbon/human/normal = chem_dose_body(null, 1)
	var/mob/living/carbon/human/half = chem_dose_body(null, 0.5)
	var/mob/living/carbon/human/big = chem_dose_body(null, 2)
	var/list/probes = list()
	var/list/left = list()
	for(var/mob/living/carbon/human/H in list(normal, half, big))
		H.bloodstr.add_reagent(CHEM_SIZE_PROBE_ID, 5)
		H.bloodstr.metabolize()
		var/datum/reagent/chem_size_probe/P = H.bloodstr.get_reagent(CHEM_SIZE_PROBE_ID)
		TEST_ASSERT_NOTNULL(P, "the probe is still in the bloodstream after one cycle")
		probes[H] = P
		left[H] = H.bloodstr.get_reagent_amount(CHEM_SIZE_PROBE_ID)
		TEST_ASSERT_NOTNULL(P.felt_removed, "the probe's effect ran for [H]")
	var/datum/reagent/chem_size_probe/PN = probes[normal]
	var/datum/reagent/chem_size_probe/PH = probes[half]
	var/datum/reagent/chem_size_probe/PB = probes[big]
	TEST_ASSERT(within_epsilon(PN.felt_factor, 1), "the normal human's effect factor is 1, got [PN.felt_factor]")
	TEST_ASSERT(within_epsilon(PH.felt_factor, 1.5), "the half-scale human's effect factor is 1.5, got [PH.felt_factor]")
	TEST_ASSERT(within_epsilon(PH.felt_removed / PN.felt_removed, 1.5), "the half-scale human feels 1.5 times the effect ([PH.felt_removed / PN.felt_removed])")
	TEST_ASSERT(within_epsilon(PH.felt_total / PN.felt_total, 1.5), "the half-scale human's felt dose is the true dose times 1.5")
	TEST_ASSERT(within_epsilon(PB.felt_removed / PN.felt_removed, 0.5), "the scale-2 human feels half the effect, got [PB.felt_removed / PN.felt_removed]")
	TEST_ASSERT(within_epsilon(left[half], left[normal]) && within_epsilon(left[big], left[normal]), "the units leaving the bloodstream do not depend on blood capacity ([left[half]], [left[normal]], [left[big]])")

/// A reagent that used to carry its own small-body doubling is scaled once, not twice.
/datum/unit_test/chem_body_size_dose_not_doubled_twice

/datum/unit_test/chem_body_size_dose_not_doubled_twice/Run()
	var/mob/living/carbon/human/normal = chem_dose_body(null, 1)
	var/mob/living/carbon/human/half = chem_dose_body(null, 0.5)
	normal.set_nutrition(100)
	half.set_nutrition(100)
	normal.ingested.add_reagent(REAGENT_ID_NUTRIMENT, 10)
	half.ingested.add_reagent(REAGENT_ID_NUTRIMENT, 10)
	normal.ingested.metabolize()
	half.ingested.metabolize()
	var/gain_normal = nutrition_of(normal) - 100
	var/gain_half = nutrition_of(half) - 100
	TEST_ASSERT(gain_normal > 0, "the normal human gains nutrition from nutriment, got [gain_normal]")
	var/factor = (new /datum/reagent/chem_size_probe()).body_dose_factor(half)
	TEST_ASSERT(within_epsilon(gain_half / gain_normal, factor), "nutriment is scaled once by the body dose factor ([gain_half / gain_normal] vs [factor])")

#undef CHEM_SIZE_PROBE_ID
