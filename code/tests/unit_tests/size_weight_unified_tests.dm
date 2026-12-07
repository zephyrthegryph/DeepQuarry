// One size and one weight for every interaction: get_effective_size() (the character's scale times its body class, mob_size) and
// get_effective_weight() (the weight pref carried by that size). A Teshari is a small body class, so at scale 1 it is smaller and lighter than a
// human at scale 1 in every check that reads them, and a human scaled down to the Teshari's size counts the same.

/// The comparison helpers: a Teshari at scale 1 is smaller and lighter than a human at scale 1; a human scaled to the Teshari's size is equal.
/datum/unit_test/size_weight_teshari_compares_small_and_light

/datum/unit_test/size_weight_teshari_compares_small_and_light/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/tesh = allocate(/mob/living/carbon/human, T, SPECIES_TESHARI)
	var/mob/living/carbon/human/human = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/shrunk = allocate(/mob/living/carbon/human, T)

	TEST_ASSERT_EQUAL(tesh.size_multiplier, 1, "the Teshari is drawn at scale 1 (its sprite is already the small one)")
	TEST_ASSERT_EQUAL(human.size_multiplier, 1, "the human is drawn at scale 1")
	TEST_ASSERT(within_epsilon(human.get_effective_size(FALSE), 1), "a human at scale 1 is effective size 1, got [human.get_effective_size(FALSE)]")
	TEST_ASSERT(tesh.get_effective_size(FALSE) < human.get_effective_size(FALSE), "a Teshari at scale 1 is smaller than a human at scale 1 ([tesh.get_effective_size(FALSE)] vs [human.get_effective_size(FALSE)])")
	TEST_ASSERT(tesh.get_effective_weight() < human.get_effective_weight(), "a Teshari at scale 1 is lighter than a human at scale 1 ([tesh.get_effective_weight()] vs [human.get_effective_weight()])")
	TEST_ASSERT(human.size_over(tesh) > 0 && tesh.size_over(human) < 0, "size_over() says the human is the larger of the two")
	TEST_ASSERT(issmall(tesh) && !issmall(human), "a Teshari counts as a small mob and a human does not")

	shrunk.resize(tesh.get_effective_size(FALSE) / human.get_effective_size(FALSE), animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	TEST_ASSERT(within_epsilon(shrunk.get_effective_size(FALSE), tesh.get_effective_size(FALSE)), "a human scaled to the Teshari's size has the Teshari's effective size ([shrunk.get_effective_size(FALSE)] vs [tesh.get_effective_size(FALSE)])")
	TEST_ASSERT(within_epsilon(shrunk.get_effective_weight(), tesh.get_effective_weight()), "a human scaled to the Teshari's size weighs what the Teshari weighs ([shrunk.get_effective_weight()] vs [tesh.get_effective_weight()])")
	TEST_ASSERT(abs(shrunk.size_over(tesh)) < 0.0001, "size_over() between the scaled human and the Teshari is zero")

/// Pick-up: a human can scoop a Teshari at scale 1 through the size check, and cannot scoop another human at scale 1.
/datum/unit_test/size_weight_teshari_pickup_uses_effective_size

/datum/unit_test/size_weight_teshari_pickup_uses_effective_size/Run()
	test_driver_begin()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/tesh = allocate(/mob/living/carbon/human, T, SPECIES_TESHARI)
	var/mob/living/carbon/human/human = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/grabber = allocate(/mob/living/carbon/human, T)
	STATE_SET(grabber, living_misc, pickup_active, TRUE)
	grabber.set_combat_mode(FALSE)

	TEST_ASSERT(grabber.size_over(tesh) >= 0.50, "the pick-up size gap to a Teshari at scale 1 reaches the 0.50 threshold, got [grabber.size_over(tesh)]")
	TEST_ASSERT(grabber.size_over(human) < 0.50, "the pick-up size gap to a human at scale 1 stays under it, got [grabber.size_over(human)]")
	TEST_ASSERT(!human.attempt_to_scoop(grabber, null, FALSE, I_HELP), "a human at scale 1 is too big to scoop")
	TEST_ASSERT(tesh.attempt_to_scoop(grabber, null, FALSE, I_HELP), "a Teshari at scale 1 is small enough to scoop")
	var/obj/item/holder/holder = tesh.loc
	TEST_ASSERT(istype(holder), "the scooped Teshari is in a holder")
	own(holder)
	TEST_ASSERT(grabber.item_is_in_hands(holder), "the grabber carries the holder")

/// Step-on: a human steps onto a Teshari at scale 1 in disarm stance and not onto another human at scale 1.
/datum/unit_test/size_weight_teshari_step_on_uses_effective_size

/datum/unit_test/size_weight_teshari_step_on_uses_effective_size/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/turf/human_turf = locate(T.x + 1, T.y, T.z)
	var/turf/other_turf = locate(T.x + 2, T.y, T.z)
	var/mob/living/carbon/human/pred = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/human_prey = allocate(/mob/living/carbon/human, human_turf)
	var/mob/living/carbon/human/tesh_prey = allocate(/mob/living/carbon/human, other_turf, SPECIES_TESHARI)

	TEST_ASSERT(!pred.handle_micro_bump_other(human_prey, 0, I_DISARM), "a human cannot step onto a human at scale 1")
	TEST_ASSERT_EQUAL(pred.loc, T, "the refused step does not move the stepper")
	TEST_ASSERT(pred.handle_micro_bump_other(tesh_prey, 0, I_DISARM), "a human can pin a Teshari at scale 1 underfoot")
	TEST_ASSERT_EQUAL(pred.loc, other_turf, "the step onto the Teshari moves the stepper onto its tile")

/// Vore size: a predator that only takes prey of 0.75 or more eats a human at scale 1, and refuses a Teshari at scale 1 and a human scaled to the Teshari's size.
/datum/unit_test/size_weight_teshari_vore_fit_uses_effective_size

/datum/unit_test/size_weight_teshari_vore_fit_uses_effective_size/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/simple_mob/vore/aggressive/deathclaw/pred = allocate(/mob/living/simple_mob/vore/aggressive/deathclaw, T)
	var/mob/living/carbon/human/tesh = allocate(/mob/living/carbon/human, T, SPECIES_TESHARI)
	var/mob/living/carbon/human/human = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/shrunk = allocate(/mob/living/carbon/human, T)
	pred.vore_min_size = 0.75
	for(var/mob/living/carbon/human/prey in list(tesh, human, shrunk))
		pref_set(prey, PREF_MOB_VORE, PREF_YES)
		pref_set(prey, PREF_DEVOUR, PREF_YES)
	shrunk.resize(tesh.get_effective_size(FALSE), animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)

	TEST_ASSERT(pred.will_eat(human), "the predator takes a human at scale 1")
	TEST_ASSERT(!pred.will_eat(tesh), "the predator refuses a Teshari at scale 1 as too small")
	TEST_ASSERT(!pred.will_eat(shrunk), "the predator refuses a human scaled to the Teshari's size the same way")

/// Weight readers use the effective weight: a heavy fall needs a heavy body at its scale, so a Teshari at any pref under the limit stays light.
/datum/unit_test/size_weight_effective_weight_follows_scale_and_pref

/datum/unit_test/size_weight_effective_weight_follows_scale_and_pref/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/human = allocate(/mob/living/carbon/human, T)
	STATE_SET(human, bodyweight, weight, 200)
	TEST_ASSERT(within_epsilon(human.get_effective_weight(), 200), "a human at scale 1 weighs its pref, got [human.get_effective_weight()]")
	human.resize(1.5, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	TEST_ASSERT(within_epsilon(human.get_effective_weight(), 450), "a human at scale 1.5 weighs the pref times 1.5 squared, got [human.get_effective_weight()]")
	STATE_SET(human, bodyweight, weight, 100)
	TEST_ASSERT(within_epsilon(human.get_effective_weight(), 225), "the weight pref moves the effective weight, got [human.get_effective_weight()]")

/// Wielding: being a small body class must not take large two-handed items from a Teshari; a monkey-sized small mob still cannot wield them.
/datum/unit_test/size_weight_teshari_still_wields_large_items

/datum/unit_test/size_weight_teshari_still_wields_large_items/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/tesh = allocate(/mob/living/carbon/human, T, SPECIES_TESHARI)
	var/mob/living/carbon/human/human = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/shrunk = allocate(/mob/living/carbon/human, T)
	shrunk.resize(0.5, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	var/obj/item/big = allocate(/obj/item, T)
	big.set_w_class(ITEMSIZE_LARGE)
	TEST_ASSERT(issmall(tesh), "the Teshari is a small body")
	TEST_ASSERT(tesh.can_wield_item(big), "a Teshari can still wield a large item")
	TEST_ASSERT(human.can_wield_item(big), "a human can wield a large item")
	TEST_ASSERT(!shrunk.can_wield_item(big), "a human scaled to half size is small and cannot wield a large item, as a small mob never could")

/// Micro penalties read the effective size: a Teshari at scale 1 and a human at 0.5 take the same gun recoil, a human at scale 1 takes none.
/datum/unit_test/size_weight_micro_gun_recoil_follows_effective_size

/datum/unit_test/size_weight_micro_gun_recoil_follows_effective_size/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/tesh = allocate(/mob/living/carbon/human, T, SPECIES_TESHARI)
	var/mob/living/carbon/human/half = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/human = allocate(/mob/living/carbon/human, T)
	half.resize(0.5, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	var/obj/item/gun/projectile/automatic/serdy/kord/gun = allocate(/obj/item/gun/projectile/automatic/serdy/kord, T)
	gun.apply_micro_recoil(tesh)
	gun.apply_micro_recoil(half)
	gun.apply_micro_recoil(human)
	TEST_ASSERT(tesh.has_status(STAT_WEAKENED), "a Teshari at scale 1 drops the gun from the recoil")
	TEST_ASSERT(half.has_status(STAT_WEAKENED), "a human at 0.5 drops the gun from the recoil")
	TEST_ASSERT(!human.has_status(STAT_WEAKENED), "a human at scale 1 takes no recoil")
	TEST_ASSERT(within_epsilon(tesh.injury_load(INJURY_CATEGORY_PHYSICAL), half.injury_load(INJURY_CATEGORY_PHYSICAL)), "the Teshari and the half-size human take the same recoil injury")
