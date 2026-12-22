// A late joiner gets the job's outfit and is drawn wearing it (playtest 2026-11-08: a Visitor joined with "nothing").

/// Equipping a joiner's outfit dresses the human, and the look on screen is the one its draw gives now.
/datum/unit_test/join_outfit_drawn/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	H.mind_initialize()
	refresh_flush()
	var/naked_key = H.rx?.look_key
	SSjob.equip_rank(H, JOB_ALT_VISITOR, TRUE, FALSE)
	refresh_flush()
	TEST_ASSERT(H.get_equipped_item(SLOT_ID_UNIFORM), "the joiner wears a uniform")
	TEST_ASSERT(H.get_equipped_item(SLOT_ID_SHOES), "and shoes")
	TEST_ASSERT(H.get_equipped_item(SLOT_ID_ID), "and carries an ID")
	TEST_ASSERT(H.look_layers()[UNIFORM_LAYER], "the draw puts the uniform on its layer")
	TEST_ASSERT(H.rx?.look_key != naked_key, "the applied look changed when the outfit went on")
	TEST_ASSERT_EQUAL(H.rx?.look_key, refresh_look(H, FALSE), "the applied look is the one the draw gives now (nothing was left undrawn)")

/// The same join with nobody looking where the joiner is made: the draw queue draws the joiner and everything it wears all the same.
/datum/unit_test/join_outfit_drawn_unseen/Run()
	draw_isolate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	H.mind_initialize()
	SSjob.equip_rank(H, JOB_ALT_VISITOR, TRUE, FALSE)
	refresh_flush()
	var/obj/item/uniform = H.get_equipped_item(SLOT_ID_UNIFORM)
	TEST_ASSERT(uniform, "the joiner wears a uniform")
	TEST_ASSERT(!H.refresh_queued, "the joiner owes no draw after the drain")
	for(var/obj/item/worn in H.get_equipped_items())
		TEST_ASSERT(!worn.refresh_queued, "[worn] owes no draw after the drain")
	TEST_ASSERT(H.look_layers()[UNIFORM_LAYER], "the draw puts the uniform on its layer")
	TEST_ASSERT_EQUAL(H.rx?.look_key, refresh_look(H, FALSE), "the joiner on screen is the one its draw gives now")

/// Every job a player can take has an outfit: a job whose outfit_type is lost (a codemod once moved the Assistant's into a proc body, so every Visitor
/// and Assistant spawned naked) equips nothing and says nothing.
/datum/unit_test/join_every_job_has_an_outfit/Run()
	for(var/rank in job_occupations_by_name())
		var/datum/job/J = SSjob.get_job(rank)
		if(!J || (J.mob_type & JOB_SILICON))
			continue
		TEST_ASSERT(J.get_outfit(null, null), "[rank] ([J.type]) has an outfit")

/// What `ref` (a type or a VARIANT() reference) names, or null when it makes nothing: the stale path a join once tripped over.
/datum/unit_test/proc/made_path(ref /*: path|text */) /*returns: path*/
	var/path = saved_type_path(ref)
	if(!ispath(path))
		return null
	if(istext(ref) && !variant_vars(path, variant_key(ref)))
		return null
	return path

/// Every slot, hand, accessory and pack entry of every outfit, and every loadout gear entry, names a thing that can be made: a collapsed family's
/// old path left as a bare `new` once ended a join with "Cannot create objects of type null", and the joiner got nothing.
/datum/unit_test/every_outfit_and_gear_path_resolves/Run()
	var/static/list/slots = list("uniform", "suit", "back", "belt", "gloves", "shoes", "head", "mask", "l_ear", "r_ear", "glasses", "id", "l_pocket", "r_pocket", "suit_store", "r_hand", "l_hand", "id_type", "pda_type", "headset", "headset_alt", "headset_earbud", "backpack", "satchel_one", "satchel_two", "messenger_bag", "sports_bag", "satchel_three")
	for(var/datum/decl/hierarchy/outfit/outfit as anything in GLOB.outfits_decls)
		for(var/slot in slots)
			var/ref = outfit.get_var_by_name(slot)
			if(isnull(ref))
				continue
			TEST_ASSERT(made_path(ref), "outfit [outfit.type] ([outfit.name]) [slot] names [ref], which makes nothing")
		for(var/list_name in list("uniform_accessories", "backpack_contents"))
			var/list/refs = outfit.get_var_by_name(list_name)
			for(var/ref in refs)
				TEST_ASSERT(made_path(ref), "outfit [outfit.type] ([outfit.name]) [list_name] names [ref], which makes nothing")
	for(var/gear_name in GLOB.gear_datums)
		var/datum/gear/G = GLOB.gear_datums[gear_name]
		TEST_ASSERT(made_path(G.path), "loadout gear [G.type] ([gear_name]) names [G.path], which makes nothing")

/// Dressing a joiner in every job's outfit completes: each outfit's worn items are made, and one that cannot be made is skipped, not fatal.
/datum/unit_test/every_job_outfit_equips/Run()
	var/list/done = list()
	for(var/rank in job_occupations_by_name())
		var/datum/job/J = SSjob.get_job(rank)
		if(!J || (J.mob_type & JOB_SILICON))
			continue
		var/datum/decl/hierarchy/outfit/outfit = J.get_outfit(null, null)
		if(!outfit || (outfit.type in done))
			continue
		done += outfit.type
		var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
		H.mind_initialize()
		TEST_ASSERT(outfit.equip(H, J.title, null), "[rank] outfit [outfit.type] equips")
		for(var/obj/item/dropped in contents_of(get_turf(H)))
			qdel(dropped) // survival gear the outfit could not place lands on the floor

/// A bad entry in an outfit is skipped (and logged) with the rest of the outfit still worn.
/datum/unit_test/outfit_skips_a_bad_entry/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	var/datum/job/J = SSjob.get_job(JOB_ALT_VISITOR)
	var/datum/decl/hierarchy/outfit/outfit = J.get_outfit(null, null)
	var/real_uniform = outfit.uniform
	outfit.uniform = "/obj/item/clothing/under/no_such_family/no_such_row"
	outfit.equip_base(H)
	outfit.uniform = real_uniform
	TEST_ASSERT(!H.get_equipped_item(SLOT_ID_UNIFORM), "the unmakeable uniform is skipped")
	TEST_ASSERT(H.get_equipped_item(SLOT_ID_SHOES), "the shoes still go on")

/// Only the private staging interval suppresses speculative self grants.
/datum/unit_test/join_private_abilities/Run()
	var/mob/new_player/lobby = allocate(/mob/new_player)
	var/mob/living/carbon/human/H = private_join_body()
	rel_set(lobby, nameof(lobby.join_body), H)
	var/list/before = H.actions?.Copy()
	H.sync_op_abilities()
	for(var/datum/action/op_ability/A in H.actions)
		TEST_ASSERT(A.action_target() || (A in before), "staging never grants speculative own buttons")
	own(own_take(lobby, nameof(lobby.join_body)))
	H.sync_op_abilities()
	var/list/seen = list()
	for(var/datum/action/op_ability/A in H.actions)
		if(!A.action_target())
			TEST_ASSERT(!seen[A.op_key], "no duplicate self grants")
			seen[A.op_key] = A
	TEST_ASSERT(length(seen), "ordinary unowned human restored its buttons")
	H.sync_op_abilities()
	for(var/datum/action/op_ability/A in H.actions)
		if(!A.action_target())
			TEST_ASSERT_EQUAL(seen[A.op_key], A, "retained action identity")

/// Interleave two preferences on the same declaration and compare with ordinary equipment.
/datum/unit_test/join_outfit_drawn_staged/Run()
	for(var/rank in list(JOB_SITE_MANAGER, JOB_INTERN))
		var/turf/T = test_floor()
		var/mob/living/carbon/human/A = new(null)
		var/mob/new_player/lobby = allocate(/mob/new_player)
		rel_set(lobby, nameof(lobby.join_body), A)
		var/mob/living/carbon/human/B = allocate(/mob/living/carbon/human, T)
		var/datum/job/J = SSjob.get_job(rank)
		TEST_ASSERT(J.private_join_wear, "[rank] takes the staged path")
		var/datum/decl/hierarchy/outfit/O = J.get_outfit(A, null)
		A.bio.backbag = 2
		var/list/rows = O.base_wear_plan(A)
		B.bio.backbag = 3
		O.base_wear_plan(B)
		B.bio.backbag = 2
		var/wall_start = REALTIMEOFDAY
		var/peak = 0
		var/total = 0
		for(var/i in 1 to length(rows))
			var/start = TICK_USAGE_REAL
			O.wear_next(A, rows, i, lobby)
			var/ms = join_ms_since(start)
			total += ms
			peak = max(peak, ms)
		TEST_ASSERT(!A.loc && !A.get_equipped_item(SLOT_ID_ID), "no placement or access card before commit")
		var/wall_ms = (REALTIMEOFDAY - wall_start) * 100
		own(own_take(lobby, nameof(lobby.join_body)))
		A.forceMove(T)
		A.mind_initialize()
		B.mind_initialize()
		defer_cleanup(null, GLOBAL_PROC_REF(gameplay_forget_mind), A.mind)
		defer_cleanup(null, GLOBAL_PROC_REF(gameplay_forget_mind), B.mind)
		var/stamp = TICK_USAGE_REAL
		SSjob.equip_rank(A, rank, TRUE, FALSE, O, total)
		var/finish_ms = join_ms_since(stamp)
		stamp = TICK_USAGE_REAL
		SSjob.equip_rank(B, rank, TRUE, FALSE)
		var/ordinary_ms = join_ms_since(stamp)
		refresh_flush()
		for(var/slot in list(SLOT_ID_UNIFORM, SLOT_ID_BACK, SLOT_ID_SHOES, SLOT_ID_EYES, SLOT_ID_EAR_L, SLOT_ID_ID))
			var/obj/item/actual = A.get_equipped_item(slot)
			var/obj/item/expected = B.get_equipped_item(slot)
			TEST_ASSERT_EQUAL(actual?.type, expected?.type, "same item in slot [slot]")
		if(rank == JOB_SITE_MANAGER)
			TEST_ASSERT(istype(A.get_equipped_item(SLOT_ID_BACK), /obj/item/storage/backpack/captain), "the other join did not swap the backpack")
		TEST_ASSERT_EQUAL(A.rx?.look_key, refresh_look(A, FALSE), "the staged outfit draws correctly")
		var/obj/item/shoes = A.get_equipped_item(SLOT_ID_SHOES)
		TEST_ASSERT(shoes && A.drop_from_inventory(shoes), "live removal immediately follows handoff")
		TEST_ASSERT(A.equip_to_slot_if_possible(shoes, SLOT_ID_SHOES), "live equipment immediately follows handoff")
		refresh_flush()
		TEST_ASSERT_EQUAL(A.rx?.look_key, refresh_look(A, FALSE), "live re-equip draws correctly")
		log_test("JOIN_STAGED: [rank], [length(rows)] slots, [total] ms wear, [wall_ms] ms wear wall, [peak] ms peak slot, [finish_ms] ms finish, [ordinary_ms] ms ordinary")

/mob/living/carbon/human/fixture_join_wear
	var/equipment_refreshes = 0 as num

/mob/living/carbon/human/fixture_join_wear/on_equipment_changed()
	..()
	equipment_refreshes++

/// Cancel every prefix through the real lobby ownership boundary.
/datum/unit_test/join_outfit_drawn_interrupted/Run()
	var/mob/new_player/lobby = allocate(/mob/new_player)
	for(var/rank in list(JOB_INTERN, JOB_SITE_MANAGER))
		var/datum/job/J = SSjob.get_job(rank)
		var/datum/decl/hierarchy/outfit/O = J.get_outfit(null, null)
		var/limit = 1
		for(var/stop = 1, stop <= limit, stop++)
			var/mob/living/carbon/human/fixture_join_wear/H = new(null)
			rel_set(lobby, nameof(lobby.join_body), H)
			H.bio.backbag = 2
			var/list/rows = O.base_wear_plan(H)
			limit = length(rows)
			var/before_wear = H.equipment_refreshes
			for(var/i in 1 to stop)
				O.wear_next(H, rows, i, lobby)
			var/obj/item/uniform = H.get_equipped_item(SLOT_ID_UNIFORM)
			TEST_ASSERT(uniform, "[rank] keeps its first slot through [stop]")
			if(stop == 1)
				TEST_ASSERT_EQUAL(H.equipment_refreshes - before_wear, 2, "ledger insertion and item.equipped both refresh, with no third refresh at the tail")
				var/mob/living/carbon/human/fixture_join_wear/live = allocate(/mob/living/carbon/human/fixture_join_wear, test_floor())
				var/before_live = live.equipment_refreshes
				O.wear_next(live, rows, 1)
				TEST_ASSERT_EQUAL(live.equipment_refreshes - before_live, 3, "ordinary wear retains the final refresh")
			if(stop == limit)
				// Replay the entire plan into occupied slots, then try an incompatible item.
				for(var/i in 1 to limit)
					O.wear_next(H, rows, i, lobby)
				TEST_ASSERT_EQUAL(H.get_equipped_item(SLOT_ID_UNIFORM), uniform, "full slots keep the original equipment")
				var/obj/item/pen/P = new(H)
				TEST_ASSERT(!H.equip_to_slot_if_possible(P, SLOT_ID_SHOES, quiet = TRUE, redraw_mob = FALSE, lobby = lobby), "a pen cannot be worn as shoes")
				TEST_ASSERT(!H.inventory_slot_id(P), "the rejected item has no worn slot")
			lobby.cancel_join_build()
			TEST_ASSERT(!lobby.join_body && QDELETED(H), "cancelling [rank] after [stop] releases its body")
