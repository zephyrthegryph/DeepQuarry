// The cost of a join, phase by phase, first join of the round against later ones (JOIN_TIMING's phases).
// Logged as JOIN_COST lines; the assertions are the per-frame budgets a join must stay under.

/// Milliseconds since `started` (a TICK_USAGE_REAL stamp).
/proc/join_ms_since(started as num) as num
	return TICK_DELTA_TO_MS(TICK_USAGE_REAL - started)

/datum/unit_test/join_phase_cost

/datum/unit_test/join_phase_cost/Run()
	var/list/join = SSjob.late_spawn(null, JOB_INTERN)
	var/turf/T = join?["turf"]
	TEST_ASSERT(isturf(T), "the job system gives a late joiner an arrivals turf")
	var/datum/preferences/test_stub/prefs = palette_test_prefs()
	for(var/round_number in 1 to 3)
		var/stamp = TICK_USAGE_REAL
		var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
		var/body_ms = join_ms_since(stamp)
		stamp = TICK_USAGE_REAL
		prefs.copy_to(H, icon_updates = TRUE)
		var/prefs_ms = join_ms_since(stamp)
		// What create_character() does to the body after the preferences are on it, step by step.
		stamp = TICK_USAGE_REAL
		H.dna.ready_dna(H)
		var/ready_dna_ms = join_ms_since(stamp)
		stamp = TICK_USAGE_REAL
		H.sync_dna_traits(TRUE)
		var/traits_ms = join_ms_since(stamp)
		stamp = TICK_USAGE_REAL
		H.sync_organ_dna()
		var/organ_dna_ms = join_ms_since(stamp)
		stamp = TICK_USAGE_REAL
		H.sync_addictions()
		var/addictions_ms = join_ms_since(stamp)
		stamp = TICK_USAGE_REAL
		H.initialize_vessel()
		var/vessel_ms = join_ms_since(stamp)
		stamp = TICK_USAGE_REAL
		H.force_update_limbs()
		H.update_transform()
		var/limbs_ms = join_ms_since(stamp)
		log_test("JOIN_COST: join [round_number] body tail: ready_dna [round(ready_dna_ms, 0.1)] ms, sync_dna_traits [round(traits_ms, 0.1)] ms, sync_organ_dna [round(organ_dna_ms, 0.1)] ms, sync_addictions [round(addictions_ms, 0.1)] ms, initialize_vessel [round(vessel_ms, 0.1)] ms, force_update_limbs [round(limbs_ms, 0.1)] ms")
		// copy_to's sanitize pass once rewrote every list pref, and each write redrew the preview: about 700 ms a join for ~45 ms of work.
		TEST_ASSERT(prefs_ms < 250, "join [round_number]: applying the preferences took [round(prefs_ms, 0.1)] ms: a clean preference is not rewritten (and its preview redrawn) on spawn")
		H.mind_initialize()
		defer_cleanup(null, GLOBAL_PROC_REF(gameplay_forget_mind), H.mind)
		stamp = TICK_USAGE_REAL
		SSjob.equip_rank(H, JOB_INTERN, TRUE, FALSE)
		var/equip_ms = join_ms_since(stamp)
		stamp = TICK_USAGE_REAL
		refresh_flush()
		var/flush_ms = join_ms_since(stamp)
		stamp = TICK_USAGE_REAL
		latejoin_register(H, JOB_INTERN, "has arrived", "Common", H.z)
		var/register_ms = join_ms_since(stamp)
		log_test("JOIN_COST: join [round_number]: body [round(body_ms, 0.1)] ms, prefs [round(prefs_ms, 0.1)] ms, equip [round(equip_ms, 0.1)] ms, first draws [round(flush_ms, 0.1)] ms, register [round(register_ms, 0.1)] ms")
	cancel_after(prefs, "preferences_preview_render")
	fdel(prefs.path)
	qdel(prefs, TRUE)

/// icon2base64 of a one-frame body-sized icon: the cost of one photo or preview frame, and its size.
/datum/unit_test/icon2base64_cost

/datum/unit_test/icon2base64_cost/Run()
	var/icon/frame = icon('icons/effects/effects.dmi', "nothing")
	var/icon/alternate = icon(frame)
	alternate.DrawBox(rgb(255, 0, 0), 1, 1, 8, 8)
	var/original = icon2base64(frame)
	TEST_ASSERT(length(original) > 0 && icon2base64(alternate) != original, "the buffer replaces its previous image")
	TEST_ASSERT_EQUAL(icon2base64(frame), original, "encoding the same image again returns its original bytes")
	var/total_ms = 0
	var/bytes = 0
	for(var/i in 1 to 20)
		var/stamp = TICK_USAGE_REAL
		var/encoded = icon2base64(frame)
		total_ms += join_ms_since(stamp)
		bytes = length(encoded)
	log_test("JOIN_COST: icon2base64 of one [frame.Width()]x[frame.Height()] frame: [round(total_ms / 20, 0.01)] ms each over 20, [bytes] base64 bytes")
	TEST_ASSERT(bytes > 0, "the icon encodes")
	// Deleting and recreating a scratch savefile on every call cost about 19 ms each once the ten slots wrapped round.
	TEST_ASSERT(total_ms / 20 < 5, "icon2base64 takes [round(total_ms / 20, 0.1)] ms a frame: its scratch savefile is reused, not rebuilt per call")

/// Count transient allocations which went through the entire destruction pipeline during a phase.
/datum/unit_test/join_dispatch_cost/proc/deletions(list/before, label as text) as null
	var/list/delta = list()
	for(var/path in SSgarbage.items)
		var/datum/qdel_item/info = SSgarbage.items[path]
		if(label && info.qdels > before[path])
			delta["[path]"] = info.qdels - before[path]
		before[path] = info.qdels
	if(label)
		log_test("JOIN_COST: [label] deletions [json_encode(delta)]")
		TEST_ASSERT(!delta["/datum/act_plan"], "[label] must not destroy borrowed action plans")

/// A recycled slot can name a different holder with the same declaration.
/datum/unit_test/join_construction_owner/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	TEST_ASSERT_NULL(construction_owner(H.dna), "a finished holder cannot defer writes")
	var/datum/own_test_child/stale = allocate(/datum/own_test_child)
	own_stamp(stale, H, nameof(H.dna))
	H.datum_flags |= DF_CONSTRUCTING
	var/real_record = construction_owner(H.dna) == H
	var/stale_record = construction_owner(stale)
	H.datum_flags &= ~DF_CONSTRUCTING
	own_unstamp(stale)
	TEST_ASSERT(real_record, "the declared DNA record publishes at birth")
	TEST_ASSERT_NULL(stale_record, "the stamp alone cannot defer a write")

/// Isolate warm construction and rank wear. Keep profiler overhead out of join_phase_cost.
/datum/unit_test/join_dispatch_cost/Run()
	var/turf/T = test_floor()
	var/list/bodies = list()
	var/mob/living/carbon/human/warm = allocate(/mob/living/carbon/human, T)
	warm.mind_initialize()
	defer_cleanup(null, GLOBAL_PROC_REF(gameplay_forget_mind), warm.mind)
	SSjob.equip_rank(warm, JOB_SITE_MANAGER, TRUE, FALSE)
	refresh_flush()
	var/list/counts = list()
	deletions(counts, null)
	// RustyDream consumes Profile requests between VM slices. Opt in only
	// for stack collection, then filter out the runner's other work.
	var/slice_profile = world.params?["join_stack_slices"]
	world.Profile(PROFILE_CLEAR)
	world.Profile(PROFILE_START)
	if(slice_profile)
		wait_ticks()
	for(var/i in 1 to 4)
		if(world.params?["profile_private"])
			var/mob/living/carbon/human/private_body = private_join_body()
			own(private_body)
			bodies += private_body
		else
			bodies += allocate(/mob/living/carbon/human, T)
	if(slice_profile)
		wait_ticks()
	world.Profile(PROFILE_STOP)
	deletions(counts, "construction")
	// Keep high-frequency ownership reads visible even when each lookup is cheap.
	step_profile_log("construction", length(bodies), 30)
	step_profile_log("construction", length(bodies), 40, "total")
	step_profile_log("construction", length(bodies), 50, "calls")
	for(var/mob/living/carbon/human/H in bodies)
		H.mind_initialize()
		defer_cleanup(null, GLOBAL_PROC_REF(gameplay_forget_mind), H.mind)
	deletions(counts, null)
	world.Profile(PROFILE_CLEAR)
	world.Profile(PROFILE_START)
	if(slice_profile)
		wait_ticks()
	for(var/mob/living/carbon/human/H in bodies)
		SSjob.equip_rank(H, JOB_SITE_MANAGER, TRUE, FALSE)
	if(slice_profile)
		wait_ticks()
	world.Profile(PROFILE_STOP)
	deletions(counts, "equipment")
	step_profile_log("equipment", length(bodies), 30)
	step_profile_log("equipment", length(bodies), 40, "total")
	step_profile_log("equipment", length(bodies), 50, "calls")
	refresh_flush()

/// Compare the private late-join path with ordinary creation in the same world.
/datum/unit_test/join_private_tree/Run()
	var/before = GLOB.direct_human_birth_count
	var/enabled = GLOB.direct_human_birth
	var/list/reference
	var/mob/living/carbon/human/unrelated = new(null)
	own(unrelated)
	TEST_ASSERT_EQUAL(GLOB.direct_human_birth_count, before, "nullspace alone never opts into direct placement")
	qdel(unrelated)
	var/repeats = clamp(text2num(world.params?["body_samples"] || "3"), 1, 100)
	for(var/i in 1 to repeats)
		// A long benchmark can exhaust a VM slice inside an action, allowing
		// the kernel to see a half-built body. Yield at a complete pair instead.
		// Each sample seeds its own RNG and starts its clock below.
		if(i > 1)
			wait_ticks()
		for(var/j in 1 to 2)
			var/direct = (i + j) % 2
			GLOB.direct_human_birth = direct
			test_rng(i)
			var/stamp = TICK_USAGE_REAL
			var/mob/living/carbon/human/H
			try
				H = direct ? private_join_body(SPECIES_HUMAN) : new /mob/living/carbon/human(null, SPECIES_HUMAN)
			catch(var/exception/fault)
				GLOB.direct_human_birth = enabled
				throw fault
			var/ms = join_ms_since(stamp)
			GLOB.direct_human_birth = enabled
			own(H)
			log_test("BODY_SAMPLE: direct=[direct] sample=[i] ms=[ms] births=[GLOB.direct_human_birth_count - before]")
			assert_body_tree(H, "private construction")
			var/list/shape = list(test_rolls(), rand(1, 1000000))
			if(i == 1)
				refresh_flush()
				TEST_ASSERT_EQUAL(H.rx?.look_key, refresh_look(H, FALSE), "first settled appearance matches a fresh draw")
			TEST_ASSERT(!(H.datum_flags & (DF_PRIVATE_ROOT | DF_CONSTRUCTING)), "root completed initialization")
			for(var/obj/item/organ/O in part_subtree(H.slot_item(SLOT_ID_PART_ROOT)))
				TEST_ASSERT(!(O.datum_flags & (DF_CONSTRUCTING | DF_TREE_BIRTH)), "every child completed publication")
				TEST_ASSERT(O.owner == H && !O.assembly_root, "part has a final owner and no constructor arguments")
				shape += "[O.type] [O.organ_tag] [O.loc.type] [O.w_class]"
			TEST_ASSERT_EQUAL(length(shape), 24, "human part count")
			if(j == 1)
				reference = shape
			TEST_ASSERT_EQUAL(json_encode(shape), json_encode(reference), "direct and ordinary anatomy agree")
			qdel(H)
	TEST_ASSERT_EQUAL(GLOB.direct_human_birth_count - before, repeats, "only private enabled constructions ran directly")

/datum/unit_test/join_organ_snapshot/Run()
	var/mob/living/carbon/human/H = private_join_body()
	own(H)
	var/obj/item/organ/O = H.slot_item(SLOT_ID_PART_ROOT)
	var/datum/dna/D = H.dna
	var/datum/forensics_crime/F = O.forensic_data
	TEST_ASSERT(F && F.has_blooddna(), "private birth records the final donor")
	TEST_ASSERT_EQUAL(F.get_blooddna()[D.unique_enzymes], D.b_type, "final blood type")
	var/list/original = F.get_blooddna()
	H.sync_organ_dna()
	TEST_ASSERT(F.get_blooddna() == original, "unchanged donor retained")
	F.merge_blooddna(null, list("other" = "A+"))
	TEST_ASSERT_EQUAL(length(F.get_blooddna()), 2, "second donor recorded")
	H.sync_organ_dna()
	TEST_ASSERT_EQUAL(length(F.get_blooddna()), 1, "reset removes other donors")
	TEST_ASSERT_EQUAL(F.get_blooddna()[D.unique_enzymes], D.b_type, "reset keeps donor type")
	TEST_ASSERT(!O.add_blooddna_organ(O.data), "same donor is not fresh")
	F.clear_blooddna()
	TEST_ASSERT(O.add_blooddna_organ(O.data), "cleared donor is fresh")
	for(var/i in 1 to 3)
		TEST_ASSERT_EQUAL(O.data.skin_color[i], D.GetUIValue(DNA_UI_SKIN_R + i - 1), "skin channel")
		TEST_ASSERT_EQUAL(O.data.hair_color[i], D.GetUIValue(DNA_UI_HAIR_R + i - 1), "hair channel")
	O.data.skin_color[1] = -1
	H.sync_organ_dna()
	TEST_ASSERT(O.data.skin_color[1] != -1, "organ color is independent of DNA")

/// Drive the real validation and cleanup boundary after losing a part.
/datum/unit_test/join_tree_abort/Run()
	var/mob/living/carbon/human/H = private_join_body()
	own(H)
	var/datum/species/S = GLOB.all_species[SPECIES_HUMAN]
	var/list/births = list()
	for(var/obj/item/organ/O in part_subtree(H.slot_item(SLOT_ID_PART_ROOT)))
		births += handle_of(O)
	var/obj/item/organ/child = handle_get(births[2])
	child.datum_flags |= DF_TREE_BIRTH | DF_CONSTRUCTING
	construction_birth(child)
	TEST_ASSERT(child.datum_flags & DF_TREE_BIRTH, "private child awaits publication")
	rx_watch_adjust(child, nameof(child.name), 1)
	construction_birth(child)
	rx_watch_adjust(child, nameof(child.name), -1)
	TEST_ASSERT(!(child.datum_flags & (DF_TREE_BIRTH | DF_CONSTRUCTING)), "a dynamic reader requires immediate delivery")
	var/obj/item/pen/live = allocate(/obj/item/pen, test_floor())
	TEST_ASSERT(!ledger_birth(live, H, SLOT_ID_PART_ROOT), "live objects cannot enter through construction")
	var/obj/item/organ/lost = handle_get(births[length(births)])
	qdel(lost)
	var/refused = FALSE
	try
		S.publish_anatomy(H, births)
	catch(var/exception/fault)
		refused = TRUE
		S.abort_anatomy(H, births)
	TEST_ASSERT(refused && QDELETED(H), "a missing mandatory child aborts the graph")
	TEST_ASSERT(!QDELETED(live), "unrelated objects survive an abort")
	for(var/key in births)
		TEST_ASSERT(!handle_get(key), "no enrolled child survives cleanup")
