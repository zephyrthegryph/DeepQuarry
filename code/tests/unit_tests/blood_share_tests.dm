// Blood amounts authored for a standard body are taken as each body's share of them (blood_share(): units * blood_capacity() /
// CHEM_REFERENCE_BLOOD): the same authored drain, bleed or refill moves the same percent of the blood on a quarter-scale Teshari (capacity 100),
// a human at scale 1 (560, unchanged numbers) and a human at scale 2 (1120). A real container (a syringe) still moves true units.

/// The three bodies every blood-share test compares: species, scale, case.
/datum/unit_test/proc/blood_share_cases() as /list
	return list(
		list(SPECIES_TESHARI, 0.25, "Teshari at 0.25"),
		list(null, 1, "human at 1"),
		list(null, 2, "human at 2"),
	)

/// The fraction of its blood capacity a body has now.
/proc/blood_share_fraction(mob/living/carbon/human/H) as num
	return H.vessel.get_reagent_amount(REAGENT_ID_BLOOD) / H.blood_capacity()

/// Clears the blood decals a drip leaves under the test bodies.
/datum/unit_test/proc/blood_share_clean() as null
	for(var/obj/effect/decal/cleanable/B in range(1, run_loc_floor_bottom_left))
		qdel(B)

/// The proc itself: a human at scale 1 gets the authored number back, other bodies their share of it.
/datum/unit_test/blood_share_scales_with_capacity

/datum/unit_test/blood_share_scales_with_capacity/Run()
	var/list/expected = list(100 / 560 * 82, 82, 164)
	var/i = 0
	for(var/list/C in blood_share_cases())
		i++
		var/mob/living/carbon/human/H = chem_dose_body(C[1], C[2])
		TEST_ASSERT(within_epsilon(H.blood_share(82), expected[i]), "[C[3]] (capacity [H.blood_capacity()]) takes [expected[i]] of an 82-unit drain, got [H.blood_share(82)]")
	var/mob/living/carbon/human/protean = chem_dose_body(SPECIES_PROTEAN, 1)
	TEST_ASSERT_EQUAL(protean.blood_share(82), 0, "a body without blood has no share")

/// A quiet bite (82), a Lleill contact (40) and husking (560, the whole capacity) leave the same percent on every body; the drinker is fed by the
/// units it actually took.
/datum/unit_test/blood_share_authored_drains_same_percent

/datum/unit_test/blood_share_authored_drains_same_percent/Run()
	for(var/list/C in blood_share_cases())
		// Bloodsuck, quiet and careful: 82 authored units, 5 nutrition per unit taken.
		var/mob/living/carbon/human/victim = chem_dose_body(C[1], C[2])
		var/mob/living/carbon/human/biter = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
		biter.set_nutrition(0)
		var/datum/act/op/A = new
		A.args = list("victim" = victim, "noise" = FALSE, "bleed" = FALSE, "from" = victim.loc)
		var/before = victim.vessel.get_reagent_amount(REAGENT_ID_BLOOD)
		biter.bloodsuck_human_done(A)
		var/taken = before - victim.vessel.get_reagent_amount(REAGENT_ID_BLOOD)
		var/left = blood_share_fraction(victim)
		log_test("BLOOD SHARE bloodsuck [C[3]]: left [left * 100]% ([taken] taken of [victim.blood_capacity()]), biter fed [nutrition_of(biter)]")
		TEST_ASSERT(within_epsilon(left, 1 - 82 / 560), "a quiet bite leaves [C[3]] at [(1 - 82 / 560) * 100]%, got [left * 100]%")
		TEST_ASSERT(within_epsilon(nutrition_of(biter), taken * 5), "the biter is fed 5 per unit taken from [C[3]] ([taken]), got [nutrition_of(biter)]")
		qdel(A)

		// Lleill contact: 40 authored units.
		var/mob/living/carbon/human/partner = chem_dose_body(C[1], C[2])
		var/mob/living/carbon/human/lleill = allocate(/mob/living/carbon/human, run_loc_floor_bottom_left)
		var/datum/act/op/L = new
		L.args = list("partner" = partner, "from" = partner.loc)
		lleill.lleill_contact_done(L)
		left = blood_share_fraction(partner)
		log_test("BLOOD SHARE lleill [C[3]]: left [left * 100]%")
		TEST_ASSERT(within_epsilon(left, 1 - 40 / 560), "a Lleill contact leaves [C[3]] at [(1 - 40 / 560) * 100]%, got [left * 100]%")
		qdel(L)

		// Husking: the whole capacity, down to the two-unit safety net of remove_blood().
		var/mob/living/carbon/human/husk = chem_dose_body(C[1], C[2])
		husk.ChangeToHusk()
		var/husk_left = husk.vessel.get_reagent_amount(REAGENT_ID_BLOOD)
		log_test("BLOOD SHARE husk [C[3]]: left [husk_left] of [husk.blood_capacity()] ([blood_share_fraction(husk) * 100]%)")
		TEST_ASSERT(husk_left <= 2.01, "husking empties [C[3]] (to the 2-unit floor), [husk_left] of [husk.blood_capacity()] left")
	blood_share_clean()

/// The xenoarchaeology vampiric drain (25..50 authored) takes the same band of percent from every body.
/datum/unit_test/blood_share_xenoarch_drain_band

/datum/unit_test/blood_share_xenoarch_drain_band/Run()
	var/obj/item/vampiric/V = allocate(/obj/item/vampiric, run_loc_floor_bottom_left)
	for(var/list/C in blood_share_cases())
		var/mob/living/carbon/human/H = chem_dose_body(C[1], C[2])
		V.bloodcall(H)
		var/lost = 1 - blood_share_fraction(H)
		log_test("BLOOD SHARE xenoarch [C[3]]: lost [lost * 100]%")
		TEST_ASSERT(lost >= 25 / 560 - 0.0001 && lost <= 50 / 560 + 0.0001, "the vampiric drain takes 25..50 of 560 as a share of [C[3]], got [lost * 100]%")
	blood_share_clean()

/// A wound's bleed and the natural refill per cycle are the same percent of capacity on every body.
/datum/unit_test/blood_share_bleed_and_regen_same_percent

/datum/unit_test/blood_share_bleed_and_regen_same_percent/Run()
	for(var/list/C in blood_share_cases())
		var/mob/living/carbon/human/H = chem_dose_body(C[1], C[2])
		var/capacity = H.blood_capacity()
		// A 20-point cut on an arm: 20 / 35.01 of a standard body per cycle.
		var/obj/item/organ/external/arm = H.get_organ(BP_R_ARM)
		var/datum/affliction/wound/W = arm.create_wound(CUT, 20)
		var/rate_share = H.blood_loss_rate(arm) / capacity
		TEST_ASSERT(within_epsilon(rate_share, (20 / 35.01) / 560), "a 20-point arm cut bleeds [(20 / 35.01) / 560 * 100]% a cycle on [C[3]], got [rate_share * 100]%")
		var/before = H.vessel.get_reagent_amount(REAGENT_ID_BLOOD)
		H.bleed(1)
		var/bled_share = (before - H.vessel.get_reagent_amount(REAGENT_ID_BLOOD)) / capacity
		log_test("BLOOD SHARE bleed [C[3]]: rate [rate_share * 100]%, one cycle bled [bled_share * 100]%")
		TEST_ASSERT(within_epsilon(bled_share, rate_share), "one cycle of the cut takes its rate from [C[3]], got [bled_share * 100]%")
		arm.remove_wound(W)
		// The refill: BLOOD_REGEN_PER_CYCLE plus STAT_BLOOD_REGEN of a standard body per cycle.
		H.vessel.remove_reagent(REAGENT_ID_BLOOD, capacity * 0.1)
		before = H.vessel.get_reagent_amount(REAGENT_ID_BLOOD)
		H.blood_advance(1)
		var/regen_share = (H.vessel.get_reagent_amount(REAGENT_ID_BLOOD) - before) / capacity
		var/expected = (BLOOD_REGEN_PER_CYCLE + H.blood_regen) / 560
		log_test("BLOOD SHARE regen [C[3]]: [regen_share * 100]% a cycle (STAT_BLOOD_REGEN [H.blood_regen])")
		TEST_ASSERT(within_epsilon(regen_share, expected), "the refill gives [C[3]] [expected * 100]% a cycle, got [regen_share * 100]%")
	blood_share_clean()

/// A syringe is a real container: a 15-unit draw takes exactly 15 units from every body.
/datum/unit_test/blood_share_syringe_draw_true_units

/datum/unit_test/blood_share_syringe_draw_true_units/Run()
	for(var/list/C in blood_share_cases())
		var/mob/living/carbon/human/H = chem_dose_body(C[1], C[2])
		var/obj/item/reagent_containers/syringe/S = allocate(/obj/item/reagent_containers/syringe, run_loc_floor_bottom_left)
		var/before = H.vessel.get_reagent_amount(REAGENT_ID_BLOOD)
		TEST_ASSERT_NOTNULL(H.take_blood(S, 15), "a syringe draws from [C[3]]")
		var/drawn = before - H.vessel.get_reagent_amount(REAGENT_ID_BLOOD)
		TEST_ASSERT(within_epsilon(drawn, 15), "a syringe draw takes 15 units from [C[3]], got [drawn]")
