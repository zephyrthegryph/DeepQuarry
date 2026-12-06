// One body-size dose for every reagent (/datum/reagent/proc/body_dose_factor(), applied once in on_mob_life()): the effect of a dose is
// CHEM_DOSE_FACTOR_SMALLEST at the smallest reachable effective size, 1 at effective size 1, CHEM_DOSE_FACTOR_LARGEST at the largest, linear
// between and clamped beyond; the units that leave the holder do not change. A Teshari at scale 1 (effective 0.5) is dosed as a human at 0.5.

#define CHEM_SIZE_PROBE_ID "chem_size_probe"

/// A reagent with no size clause of its own: it records what its blood effect received.
/datum/reagent/chem_size_probe
	name = "chem size probe"
	id = CHEM_SIZE_PROBE_ID
	description = "Records the dose its effect felt."
	var/tmp/felt_removed
	var/tmp/felt_total
	var/tmp/felt_factor

/datum/reagent/chem_size_probe/affect_blood(mob/living/carbon/M, alien, removed)
	felt_removed = removed
	felt_total = felt_dose()
	felt_factor = dose_factor

/// The curve itself: the anchors, the straight lines between them, and the clamp beyond the ends.
/datum/unit_test/chem_body_size_dose_curve

/datum/unit_test/chem_body_size_dose_curve/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
	var/datum/reagent/R = new /datum/reagent/chem_size_probe()
	var/small_end = RESIZE_MINIMUM * MOB_CLASS_SIZE(MOB_SMALL)
	var/large_end = RESIZE_MAXIMUM * MOB_CLASS_SIZE(MOB_MEDIUM)
	H.resize(1, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	TEST_ASSERT(within_epsilon(R.body_dose_factor(H), CHEM_DOSE_FACTOR_NORMAL), "a human at scale 1 is dosed x1, got [R.body_dose_factor(H)]")
	H.resize(small_end, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	TEST_ASSERT(within_epsilon(R.body_dose_factor(H), CHEM_DOSE_FACTOR_SMALLEST), "the smallest reachable size is dosed x[CHEM_DOSE_FACTOR_SMALLEST], got [R.body_dose_factor(H)]")
	H.resize(0.05, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	TEST_ASSERT(within_epsilon(R.body_dose_factor(H), CHEM_DOSE_FACTOR_SMALLEST), "smaller than the smallest reachable size is clamped, got [R.body_dose_factor(H)]")
	H.resize(RESIZE_MAXIMUM, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	TEST_ASSERT(within_epsilon(R.body_dose_factor(H), CHEM_DOSE_FACTOR_LARGEST), "the largest reachable size is dosed x[CHEM_DOSE_FACTOR_LARGEST], got [R.body_dose_factor(H)]")
	H.resize(5, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	TEST_ASSERT(within_epsilon(R.body_dose_factor(H), CHEM_DOSE_FACTOR_LARGEST), "larger than the largest reachable size is clamped, got [R.body_dose_factor(H)]")
	// Halfway between the anchors on each side.
	H.resize(1 - (1 - small_end) / 2, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	TEST_ASSERT(within_epsilon(R.body_dose_factor(H), (CHEM_DOSE_FACTOR_NORMAL + CHEM_DOSE_FACTOR_SMALLEST) / 2), "halfway to the small end is halfway to its factor, got [R.body_dose_factor(H)]")
	H.resize(1 + (large_end - 1) / 2, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	TEST_ASSERT(within_epsilon(R.body_dose_factor(H), (CHEM_DOSE_FACTOR_NORMAL + CHEM_DOSE_FACTOR_LARGEST) / 2), "halfway to the large end is halfway to its factor, got [R.body_dose_factor(H)]")

/// A Teshari at scale 1 and a human at 0.5 are dosed the same.
/datum/unit_test/chem_body_size_dose_teshari_equals_half_human

/datum/unit_test/chem_body_size_dose_teshari_equals_half_human/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/tesh = allocate(/mob/living/carbon/human, T, SPECIES_TESHARI)
	var/mob/living/carbon/human/half = allocate(/mob/living/carbon/human, T)
	half.resize(0.5, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	var/datum/reagent/R = new /datum/reagent/chem_size_probe()
	TEST_ASSERT(within_epsilon(R.body_dose_factor(tesh), R.body_dose_factor(half)), "a Teshari at scale 1 and a human at 0.5 are dosed alike ([R.body_dose_factor(tesh)] vs [R.body_dose_factor(half)])")
	TEST_ASSERT(R.body_dose_factor(tesh) > CHEM_DOSE_FACTOR_NORMAL, "a Teshari is dosed above normal, got [R.body_dose_factor(tesh)]")

/// Through the real metabolism: the effect of a reagent with no size clause scales by the factor, the units leaving the holder do not.
/datum/unit_test/chem_body_size_dose_metabolism

/datum/unit_test/chem_body_size_dose_metabolism/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/normal = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/half = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/big = allocate(/mob/living/carbon/human, T)
	half.resize(0.5, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	big.resize(RESIZE_MAXIMUM, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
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
	TEST_ASSERT(within_epsilon(PH.felt_removed / PN.felt_removed, PH.felt_factor), "the half-size human's effect amount is the normal amount times its factor ([PH.felt_removed / PN.felt_removed] vs [PH.felt_factor])")
	TEST_ASSERT(within_epsilon(PH.felt_total / PN.felt_total, PH.felt_factor), "the half-size human's felt dose is the true dose times its factor")
	TEST_ASSERT(within_epsilon(PB.felt_removed / PN.felt_removed, CHEM_DOSE_FACTOR_LARGEST), "the largest human feels half the effect, got [PB.felt_removed / PN.felt_removed]")
	TEST_ASSERT(within_epsilon(left[half], left[normal]) && within_epsilon(left[big], left[normal]), "the units leaving the bloodstream do not depend on size ([left[half]], [left[normal]], [left[big]])")

/// A reagent that used to carry its own small-body doubling is scaled once, not twice.
/datum/unit_test/chem_body_size_dose_not_doubled_twice

/datum/unit_test/chem_body_size_dose_not_doubled_twice/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/normal = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/half = allocate(/mob/living/carbon/human, T)
	half.resize(0.5, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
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
	TEST_ASSERT(within_epsilon(gain_half / gain_normal, factor), "nutriment is scaled once by the body-size factor ([gain_half / gain_normal] vs [factor])")

#undef CHEM_SIZE_PROBE_ID
