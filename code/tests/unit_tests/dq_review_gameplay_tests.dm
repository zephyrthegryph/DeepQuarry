// Regression tests for the 2026-11-30 review of the living-thing domains and the shared library: reagent holder arithmetic, stacked body effects,
// dead simple mobs, pack flow fields, missing limbs, revival refusals, aborted destroys, stun projectiles and slot equips.

// --- Reagent holder ------------------------------------------------------------------------------

/// A holder whose maximum fell under its contents takes nothing more in: it does not subtract what is there.
/datum/unit_test/dq_reagents_add_over_capacity_adds_nothing

/datum/unit_test/dq_reagents_add_over_capacity_adds_nothing/Run()
	var/datum/reagents/R = new /datum/reagents(100)
	R.add_reagent(REAGENT_ID_WATER, 50, safety = 1)
	R.set_maximum_volume(20)
	TEST_ASSERT_EQUAL(R.add_reagent(REAGENT_ID_WATER, 10, safety = 1), 0, "an over-full holder refuses an add")
	TEST_ASSERT_EQUAL(R.get_reagent_amount(REAGENT_ID_WATER), 50, "the add took nothing out")
	TEST_ASSERT_EQUAL(R.add_reagent(REAGENT_ID_SUGAR, 10, safety = 1), 0, "it refuses a new reagent too")
	TEST_ASSERT_EQUAL(R.get_reagent_amount(REAGENT_ID_SUGAR), 0, "no negative reagent was made")
	qdel(R)

/// The dialysis flag counts for the first dose of a reagent too, and a returnable top-up does not undo it.
/datum/unit_test/dq_reagents_dialysis_flag_on_first_add

/datum/unit_test/dq_reagents_dialysis_flag_on_first_add/Run()
	var/datum/reagents/R = new /datum/reagents(100)
	R.add_reagent(REAGENT_ID_WATER, 5, safety = 1, can_dialysis = FALSE)
	var/datum/reagent/water = R.reagent_by_id[REAGENT_ID_WATER]
	TEST_ASSERT_NOTNULL(water, "the water went in")
	TEST_ASSERT(!water.dialysis_returnable, "the first dose of a non-returnable reagent is not returnable")
	R.add_reagent(REAGENT_ID_WATER, 5, safety = 1)
	TEST_ASSERT(!water.dialysis_returnable, "a returnable top-up does not make the stack returnable")
	R.add_reagent(REAGENT_ID_SUGAR, 5, safety = 1)
	var/datum/reagent/sugar = R.reagent_by_id[REAGENT_ID_SUGAR]
	TEST_ASSERT(sugar.dialysis_returnable, "an ordinary add stays returnable")
	qdel(R)

/// Two reagents under the minimum at once are both taken out by one update_total(), with no pass reading one that is already gone.
/datum/unit_test/dq_reagents_update_total_two_depleted

/datum/unit_test/dq_reagents_update_total_two_depleted/Run()
	var/datum/reagents/R = new /datum/reagents(100)
	R.add_reagent(REAGENT_ID_WATER, 5, safety = 1)
	R.add_reagent(REAGENT_ID_SUGAR, 5, safety = 1)
	R.add_reagent(REAGENT_ID_BLOOD, 5, safety = 1)
	var/datum/reagent/water = R.reagent_by_id[REAGENT_ID_WATER]
	var/datum/reagent/sugar = R.reagent_by_id[REAGENT_ID_SUGAR]
	water.set_volume(0)
	sugar.set_volume(0)
	R.update_total()
	TEST_ASSERT_EQUAL(R.get_reagent_amount(REAGENT_ID_WATER), 0, "the depleted water is gone")
	TEST_ASSERT_EQUAL(R.get_reagent_amount(REAGENT_ID_SUGAR), 0, "the depleted sugar is gone")
	TEST_ASSERT_EQUAL(R.total_volume, 5, "only the blood is left in the total")
	qdel(R)

// --- Body effects --------------------------------------------------------------------------------

/// A stack ending takes its own name off, not the oldest one's: a short stack added after a long one leaves the long one's timer owned and running.
/datum/unit_test/dq_body_effect_stacks_expire_their_own

/datum/unit_test/dq_body_effect_stacks_expire_their_own/Run()
	scheduler_test_begin()
	var/mob/living/carbon/human/H = new(null)
	H.apply_body_effect(/datum/body_effect/dq_test_stack, 60 SECONDS)
	H.apply_body_effect(/datum/body_effect/dq_test_stack, 10 SECONDS)
	TEST_ASSERT_EQUAL(H.body_effect_stacks(/datum/body_effect/dq_test_stack), 2, "two stacks")
	scheduler_advance(11)
	TEST_ASSERT_EQUAL(H.body_effect_stacks(/datum/body_effect/dq_test_stack), 1, "the short stack ended")
	TEST_ASSERT_EQUAL(length(H.body_effect_stack_names(/datum/body_effect/dq_test_stack)), 1, "one timed stack is still named")
	TEST_ASSERT(H.body_effect_remaining(/datum/body_effect/dq_test_stack) > 40 SECONDS, "the long stack's timer is the one that is left, with its time")
	H.remove_body_effect(/datum/body_effect/dq_test_stack, TRUE)
	H.apply_body_effect(/datum/body_effect/dq_test_stack, 300 SECONDS)
	scheduler_advance(60)
	TEST_ASSERT(H.has_body_effect(/datum/body_effect/dq_test_stack), "the removed stack's timer did not fire into the new application")
	qdel(H)
	scheduler_test_end()

/// A stack that holds until removed keeps the effect on when a timed one runs out.
/datum/unit_test/dq_body_effect_timed_expiry_keeps_held_stack

/datum/unit_test/dq_body_effect_timed_expiry_keeps_held_stack/Run()
	scheduler_test_begin()
	var/mob/living/carbon/human/H = new(null)
	H.apply_body_effect(/datum/body_effect/dq_test_stack)
	H.apply_body_effect(/datum/body_effect/dq_test_stack, 2 SECONDS)
	TEST_ASSERT_EQUAL(H.body_effect_stacks(/datum/body_effect/dq_test_stack), 2, "a held stack and a timed one")
	scheduler_advance(3)
	TEST_ASSERT(H.has_body_effect(/datum/body_effect/dq_test_stack), "the held stack outlives the timed one")
	TEST_ASSERT_EQUAL(H.body_effect_stacks(/datum/body_effect/dq_test_stack), 1, "one stack is left")
	H.remove_body_effect(/datum/body_effect/dq_test_stack, TRUE)
	qdel(H)
	scheduler_test_end()

// --- Life, revival, body ---------------------------------------------------------------------------

/// A dead simple mob keeps its load afflictions but has nothing for the life status step to do.
/datum/unit_test/dq_dead_simple_mob_life_status_parks

/datum/unit_test/dq_dead_simple_mob_life_status_parks/Run()
	var/mob/living/simple_mob/animal/passive/mouse/M = allocate(/mob/living/simple_mob/animal/passive/mouse)
	M.injure(INJURY_BLUNT, 2, flags = INJURE_SILENT)
	M.death()
	TEST_ASSERT_EQUAL(M.stat, DEAD, "the mouse died")
	TEST_ASSERT(LAZYLEN(M.body.afflictions) > 0, "setup: the corpse still holds its load afflictions")
	TEST_ASSERT(!M.life_status_due(), "a dead simple mob's life status step is not due")

/// A hit aimed at a limb the body no longer has lands nowhere; a hit with no zone still spreads.
/datum/unit_test/dq_injury_at_missing_limb_applies_nothing

/datum/unit_test/dq_injury_at_missing_limb_applies_nothing/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/organ/external/leg = H.get_organ(BP_L_LEG)
	TEST_ASSERT_NOTNULL(leg, "the human has a left leg")
	leg.droplimb(TRUE, DROPLIMB_EDGE)
	own(leg)
	TEST_ASSERT(!H.has_body_part(BP_L_LEG), "the leg is gone")
	var/before = LAZYLEN(H.body.afflictions)
	TEST_ASSERT_EQUAL(H.injure(INJURY_BLUNT, 10, BP_L_LEG, flags = INJURE_SILENT), 0, "a hit on the missing leg applies nothing")
	TEST_ASSERT_EQUAL(LAZYLEN(H.body.afflictions), before, "and wounds no other limb")
	TEST_ASSERT(H.injure(INJURY_BLUNT, 10, null, flags = INJURE_SILENT) > 0, "a hit with no zone still lands on the body")

/// A refused revival heals nothing: a living mob asked to revive with REVIVE_HEAL stays as hurt as it was.
/datum/unit_test/dq_revive_refusal_does_not_heal

/datum/unit_test/dq_revive_refusal_does_not_heal/Run()
	var/mob/living/simple_mob/animal/passive/mouse/M = allocate(/mob/living/simple_mob/animal/passive/mouse)
	M.injure(INJURY_BLUNT, 1, flags = INJURE_SILENT)
	var/loads = LAZYLEN(M.body.afflictions)
	TEST_ASSERT(loads > 0, "setup: the mouse is hurt")
	TEST_ASSERT_EQUAL(M.return_from_death("unit test", src, REVIVE_HEAL), "not dead", "a living mob is refused")
	TEST_ASSERT_EQUAL(LAZYLEN(M.body.afflictions), loads, "the refusal healed nothing")

// --- AI --------------------------------------------------------------------------------------------

/// A pack whose members chase more distinct goals than the old cache of three holds builds one field per goal, not one per step.
/datum/unit_test/dq_ai_pack_flow_fields_cover_every_goal

/datum/unit_test/dq_ai_pack_flow_fields_cover_every_goal/Run()
	var/mob/living/simple_mob/A = pack_mob(0)
	pack_mob(0)
	pack_mob(1)
	pack_mob(1)
	var/datum/ai_pack/P = A.ai_brain.pack
	TEST_ASSERT_EQUAL(length(P.members), 4, "four mobs formed one pack")
	TEST_ASSERT(P.flow_field_capacity() >= 4, "the cache holds a field for each member's goal")
	var/list/goals = list(ai_floor(3), ai_floor(7), ai_floor(11), ai_floor(14))
	var/builds = P.flow_builds
	for(var/round in 1 to 3)
		for(var/turf/goal as anything in goals)
			P.flow_step(A.ai_brain, goal)
	TEST_ASSERT_EQUAL(P.flow_builds, builds + 4, "four goals over three rounds built four fields")

// --- Destroy transaction -----------------------------------------------------------------------------

/// A closet whose unbind step faults before the contents phase.
/obj/structure/closet/dq_unbind_fault

/obj/structure/closet/dq_unbind_fault/lifecycle_unbind()
	. = ..()
	CRASH("dq unbind fault")

/// A destroy that faults before the contents phase still spills what the closet holds.
/datum/unit_test/dq_aborted_destroy_spills_contents

/datum/unit_test/dq_aborted_destroy_spills_contents/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/obj/structure/closet/dq_unbind_fault/box = new(T)
	var/obj/item/pen/pen = new(box)
	TEST_ASSERT_EQUAL(pen.loc, box, "setup: the pen is inside the closet")
	set_global("dq_caught_capture", list())
	qdel(box)
	var/list/capture = GLOB.dq_caught_capture
	set_global("dq_caught_capture", null)
	TEST_ASSERT(length(capture), "the fault was reported")
	TEST_ASSERT(QDELETED(box), "the closet is gone")
	TEST_ASSERT(!QDELETED(pen), "the pen was not deleted with it")
	TEST_ASSERT_EQUAL(pen.loc, T, "the pen spilled onto the closet's turf")
	qdel(pen)

// --- Projectiles -----------------------------------------------------------------------------------

/// A holder that will not let go of what is inside it.
/obj/structure/closet/dq_release_refuser

/obj/structure/closet/dq_release_refuser/release_refusal(atom/movable/thing, mob/user)
	return "dq test refusal"

/// A stun round that hit is still there for the rest of the hit (its messages and impact), and is used up by the caller, not inside bullet_act().
/datum/unit_test/dq_stun_projectile_survives_bullet_act

/datum/unit_test/dq_stun_projectile_survives_bullet_act/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/obj/item/projectile/energy/electrode/P = new(T)
	H.bullet_act(P, BP_TORSO)
	TEST_ASSERT(!QDELETED(P), "bullet_act() left the stun projectile for its caller to use up")
	qdel(P)

/// A projectile whose holder refuses to release it is deleted, not left unfired.
/datum/unit_test/dq_projectile_refused_release_is_deleted

/datum/unit_test/dq_projectile_refused_release_is_deleted/Run()
	var/turf/T = run_loc_floor_bottom_left
	var/obj/structure/closet/dq_release_refuser/box = new(T)
	var/obj/item/projectile/energy/electrode/P = new(box)
	var/obj/item/pen/target = allocate(/obj/item/pen, T)
	P.fire(0, target)
	TEST_ASSERT(QDELETED(P), "the refused projectile was deleted")
	qdel(box)

// --- Equipping ---------------------------------------------------------------------------------------

/// A pen that counts how many times dropped() ran on it.
/obj/item/pen/dq_drop_count
	var/drops = 0

/obj/item/pen/dq_drop_count/dropped(mob/user, equipping, slot)
	. = ..()
	drops++

/// A slot that refuses the item is asked before dropped() runs: the item keeps what dropped() would have undone.
/datum/unit_test/dq_equip_refusal_does_not_drop_first

/datum/unit_test/dq_equip_refusal_does_not_drop_first/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/pen/dq_drop_count/pen = allocate(/obj/item/pen/dq_drop_count, H.loc)
	TEST_ASSERT(H.put_in_hands(pen), "setup: the pen is in a hand")
	var/obj/item/organ/external/hand = H.get_organ(BP_L_HAND)
	hand.droplimb(clean = TRUE, disintegrate = DROPLIMB_EDGE)
	own(hand)
	var/drops = pen.drops
	TEST_ASSERT(!H.equip_to_slot(pen, SLOT_ID_HAND_L), "the missing hand refuses the pen")
	TEST_ASSERT_EQUAL(pen.drops, drops, "dropped() did not run for a move that was refused")

/// A pen moved from a pocket into a hand has left its slot: dropped() runs for it.
/datum/unit_test/dq_pocket_to_hand_runs_dropped

/datum/unit_test/dq_pocket_to_hand_runs_dropped/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human)
	var/obj/item/pen/dq_drop_count/pen = allocate(/obj/item/pen/dq_drop_count, H.loc)
	var/obj/item/clothing/under/color/grey/suit = allocate(/obj/item/clothing/under/color/grey, H.loc)
	TEST_ASSERT(H.equip_to_slot(suit, SLOT_ID_UNIFORM), "setup: the human wears a jumpsuit (pockets need one)")
	TEST_ASSERT(H.equip_to_slot(pen, SLOT_ID_POCKET_L), "setup: the pen is in a pocket")
	var/drops = pen.drops
	TEST_ASSERT(H.put_in_hand_slot(pen, SLOT_ID_HAND_R), "the pen goes to the right hand")
	TEST_ASSERT_EQUAL(pen.drops, drops + 1, "leaving the pocket ran dropped() once")

// --- Pipe network commit ---------------------------------------------------------------------------

/// A commit list with a truncated tail still gives the regions before it, and names what was wrong.
/datum/unit_test/dq_pipe_commit_reader_keeps_complete_regions

/datum/unit_test/dq_pipe_commit_reader_keeps_complete_regions/Run()
	var/list/whole = list(100, 2, 0, 5, 10, 11)
	var/list/parsed = SSair.rust_read_pipe_commit(whole)
	TEST_ASSERT_EQUAL(length(parsed[1]), 1, "one complete region")
	TEST_ASSERT_NULL(parsed[4], "a whole list has no fault")
	var/list/short_body = whole + list(200, 3, 0, 7, 12)
	parsed = SSair.rust_read_pipe_commit(short_body)
	TEST_ASSERT_EQUAL(length(parsed[1]), 1, "the region whose ports are cut off is dropped, the one before it kept")
	TEST_ASSERT_NOTNULL(parsed[4], "the truncated region is named")
	var/list/short_header = whole + list(200, 3)
	parsed = SSair.rust_read_pipe_commit(short_header)
	TEST_ASSERT_EQUAL(length(parsed[1]), 1, "a truncated header drops only itself")
	TEST_ASSERT_NOTNULL(parsed[4], "and is named")
