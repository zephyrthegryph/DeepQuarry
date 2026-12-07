// pref_allows(): the one question about a character's consent preferences (code/content/vore/prefs/).

/// A mechanic the owner refuses answers with the generic refusal, never a reason naming the preference; one the owner allows answers null.
/datum/unit_test/pref_allows_refusal_is_generic

/datum/unit_test/pref_allows_refusal_is_generic/Run()
	var/list/pair = vore_test_pair()
	var/mob/living/carbon/human/pred = pair[1]
	var/mob/living/carbon/human/prey = pair[2]
	TEST_ASSERT_NULL(pref_allows(prey, pred, PREF_DEVOUR), "a character who has not changed their settings allows being eaten")
	pref_set(prey, PREF_DEVOUR, PREF_NO)
	TEST_ASSERT_EQUAL(pref_allows(prey, pred, PREF_DEVOUR), PREF_REFUSAL, "a refusal is the generic text")
	TEST_ASSERT(!pref_allowed(prey, pred, PREF_DEVOUR), "and pref_allowed() agrees")
	TEST_ASSERT(!can_vore(pred, prey), "the can_vore() check goes through it")
	pref_set(prey, PREF_DEVOUR, PREF_YES)
	TEST_ASSERT(pref_allowed(prey, pred, PREF_DEVOUR), "allowing again allows")
	TEST_ASSERT_EQUAL(pref_allows(null, pred, PREF_DEVOUR), PREF_REFUSAL, "nobody's settings allow nothing")

/// A two-way mechanic holds only when both characters allow it, whichever of them is asked about.
/datum/unit_test/pref_allows_two_way_needs_both

/datum/unit_test/pref_allows_two_way_needs_both/Run()
	var/list/pair = vore_test_pair()
	var/mob/living/carbon/human/a = pair[1]
	var/mob/living/carbon/human/b = pair[2]
	pref_set(a, PREF_STEP, PREF_YES)
	pref_set(b, PREF_STEP, PREF_NO)
	TEST_ASSERT_EQUAL(pref_allows(a, b, PREF_STEP), PREF_REFUSAL, "the other character's refusal is enough")
	TEST_ASSERT_EQUAL(pref_allows(b, a, PREF_STEP), PREF_REFUSAL, "from either side")
	pref_set(b, PREF_STEP, PREF_YES)
	TEST_ASSERT_NULL(pref_allows(a, b, PREF_STEP), "both allowing allows")
	TEST_ASSERT_NULL(pref_allows(b, a, PREF_STEP), "from either side")
	// A one-way mechanic looks only at its owner.
	pref_set(a, PREF_RESIZE, PREF_NO)
	pref_set(b, PREF_RESIZE, PREF_YES)
	TEST_ASSERT_EQUAL(pref_allows(a, b, PREF_RESIZE), PREF_REFUSAL, "the owner's own setting decides a one-way mechanic")
	TEST_ASSERT_NULL(pref_allows(b, a, PREF_RESIZE), "and not the actor's")

/// The "mobs may hunt me" setting is about non-player animals only.
/datum/unit_test/pref_allows_mob_vore_is_about_animals

/datum/unit_test/pref_allows_mob_vore_is_about_animals/Run()
	var/mob/living/carbon/human/prey = allocate(/mob/living/carbon/human, test_floor())
	var/mob/living/carbon/human/player_like = allocate(/mob/living/carbon/human, test_floor())
	var/mob/living/simple_mob/animal/passive/mouse/mouse = allocate(/mob/living/simple_mob/animal/passive/mouse, test_floor())
	pref_set(prey, PREF_MOB_VORE, PREF_NO)
	TEST_ASSERT_EQUAL(pref_allows(prey, mouse, PREF_MOB_VORE), PREF_REFUSAL, "an animal nobody plays is refused")
	TEST_ASSERT_NULL(pref_allows(prey, player_like, PREF_MOB_VORE), "another character is not what the setting is about")
	pref_set(prey, PREF_MOB_VORE, PREF_YES)
	TEST_ASSERT_NULL(pref_allows(prey, mouse, PREF_MOB_VORE), "allowing lets the animal")

/// The soulcatcher settings share one flag field and stay independent; a toggle flips one.
/datum/unit_test/pref_store_flag_settings_are_independent

/datum/unit_test/pref_store_flag_settings_are_independent/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	pref_set(H, PREF_SOUL_CAPTURE, PREF_YES)
	TEST_ASSERT_EQUAL(pref_setting(H, PREF_SOUL_CAPTURE), PREF_YES, "capture is set")
	TEST_ASSERT_EQUAL(pref_setting(H, PREF_SOUL_TRANSFER), PREF_NO, "and transfer is not")
	TEST_ASSERT_EQUAL(pref_toggle(H, PREF_SOUL_TRANSFER), PREF_YES, "a toggle returns the new setting")
	pref_set(H, PREF_SOUL_CAPTURE, PREF_NO)
	TEST_ASSERT_EQUAL(pref_setting(H, PREF_SOUL_TRANSFER), PREF_YES, "clearing capture leaves transfer")

/// A record written to JSON and read back holds the same settings, and a wrong-typed or out-of-range value cannot load.
/datum/unit_test/pref_store_round_trip_and_bounds

/datum/unit_test/pref_store_round_trip_and_bounds/Run()
	var/datum/record/vore_prefs/R = allocate(/datum/record/vore_prefs)
	pref_record_set(R, pref_mechanic_of(PREF_DEVOUR), PREF_NO)
	pref_record_set(R, pref_mechanic_of(PREF_SOUL_TAKEOVER), PREF_YES)
	R.max_voreoverlay_alpha = 17
	var/list/json = json_decode(json_encode(pref_encode(R)))
	var/datum/record/vore_prefs/loaded = allocate(/datum/record/vore_prefs)
	pref_decode(loaded, json)
	TEST_ASSERT_EQUAL(pref_setting_of(loaded, pref_mechanic_of(PREF_DEVOUR)), PREF_NO, "a refusal survives the file")
	TEST_ASSERT_EQUAL(pref_setting_of(loaded, pref_mechanic_of(PREF_SOUL_TAKEOVER)), PREF_YES, "so does a flag")
	TEST_ASSERT_EQUAL(loaded.max_voreoverlay_alpha, 17, "and a number")
	var/datum/record/vore_prefs/hostile = allocate(/datum/record/vore_prefs)
	pref_decode(hostile, list("devourable" = "yes please", "digestable" = 99, "max_voreoverlay_alpha" = 5000, "nutrition_messages" = list("one", 5), "soulcatcher_pref_flags" = 0xFFFF))
	TEST_ASSERT_EQUAL(pref_setting_of(hostile, pref_mechanic_of(PREF_DEVOUR)), PREF_YES, "a text where a setting belongs leaves the default")
	TEST_ASSERT_EQUAL(hostile.digestable, PREF_ASK, "a setting is bounded to the known ones")
	TEST_ASSERT_EQUAL(hostile.max_voreoverlay_alpha, 255, "an alpha is bounded")
	TEST_ASSERT_EQUAL(length(hostile.nutrition_messages), 10, "the examine texts are exactly ten")
	TEST_ASSERT_EQUAL(hostile.nutrition_messages[2], "", "and a non-text entry is empty")
	TEST_ASSERT_EQUAL(hostile.soulcatcher_pref_flags & ~(SOULCATCHER_ALLOW_CAPTURE | SOULCATCHER_ALLOW_TRANSFER | SOULCATCHER_ALLOW_DELETION | SOULCATCHER_ALLOW_DELETION_INSTANT | SOULCATCHER_ALLOW_TAKEOVER), 0, "unknown flag bits do not load")

/// One set of defaults: the saved-file side's (an away-from-keyboard character, step mechanics and stripping are off until chosen).
/datum/unit_test/pref_store_one_set_of_defaults

/datum/unit_test/pref_store_one_set_of_defaults/Run()
	var/datum/record/vore_prefs/R = allocate(/datum/record/vore_prefs)
	for(var/id in list(PREF_AFK_PREY, PREF_AFK_PRED, PREF_STEP, PREF_STRIP))
		TEST_ASSERT_EQUAL(pref_setting_of(R, pref_mechanic_of(id)), PREF_NO, "[id] is off by default")
	for(var/id in list(PREF_DEVOUR, PREF_DIGEST, PREF_ABSORB, PREF_HEAL, PREF_RESIZE, PREF_PICKUP, PREF_CAPTURE_CRYSTAL, PREF_BORG_PETTING))
		TEST_ASSERT_EQUAL(pref_setting_of(R, pref_mechanic_of(id)), PREF_YES, "[id] is on by default")
	var/datum/vore_preferences/save = allocate(/datum/vore_preferences)
	TEST_ASSERT_NOTNULL(save.prefs, "a vore save holds the record, not a second list of vars")
	TEST_ASSERT(!("digestable" in save.vars), "and none of the settings themselves")

/// An older vore file loads as the same behaviour: a missing step or strip setting is on, as before, and a setting it holds is kept.
/datum/unit_test/pref_store_old_file_migrates

/datum/unit_test/pref_store_old_file_migrates/Run()
	var/datum/vore_preferences/save = allocate(/datum/vore_preferences)
	var/list/old = list("version" = 2, "devourable" = FALSE, "strip_pref" = FALSE)
	old = save.patch_version(old, 2)
	var/datum/record/vore_prefs/R = allocate(/datum/record/vore_prefs)
	pref_decode(R, old)
	TEST_ASSERT_EQUAL(pref_setting_of(R, pref_mechanic_of(PREF_DEVOUR)), PREF_NO, "a refusal in the old file stays a refusal")
	TEST_ASSERT_EQUAL(pref_setting_of(R, pref_mechanic_of(PREF_STRIP)), PREF_NO, "an explicit strip refusal is kept")
	TEST_ASSERT_EQUAL(pref_setting_of(R, pref_mechanic_of(PREF_STEP)), PREF_YES, "a missing step setting loads as it used to")
