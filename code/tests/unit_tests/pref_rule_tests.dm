// Rules on top of the settings (code/content/vore/prefs/pref_rule_eval.dm, pref_rule_store.dm).

/// A rule row with the verdict and one condition.
/proc/test_pref_rule(verdict, kind, arg = null, amount = 0, negate = FALSE)
	return list(PRK_VERDICT = verdict, PRK_CONDITIONS = list(list(PRK_KIND = kind, PRK_NEGATE = negate ? 1 : 0, PRK_ARG = arg, PRK_AMOUNT = amount)))

/datum/unit_test/proc/rule_pair(actor_scale = 1.5)
	var/list/pair = vore_test_pair()
	var/mob/living/carbon/human/actor = pair[1]
	var/mob/living/carbon/human/owner = pair[2]
	actor.resize(actor_scale, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	return list(owner, actor)

/datum/unit_test/pref_rule_first_match_wins

/datum/unit_test/pref_rule_first_match_wins/Run()
	var/list/pair = rule_pair()
	var/mob/living/carbon/human/owner = pair[1]
	var/mob/living/carbon/human/actor = pair[2]
	pref_set(owner, PREF_DEVOUR, PREF_NO)
	TEST_ASSERT_NULL(pref_rule_add(owner, PREF_DEVOUR, test_pref_rule(PREF_YES, PRC_SIZE_REL, PRA_LARGER)), "a rule is added")
	TEST_ASSERT_NULL(pref_rule_add(owner, PREF_DEVOUR, test_pref_rule(PREF_NO, PRC_SIZE_REL, PRA_LARGER)), "a second rule is added")
	TEST_ASSERT_NULL(pref_allows(owner, actor, PREF_DEVOUR), "the first matching rule (yes) beats the later one and the setting")
	TEST_ASSERT_NULL(pref_rule_move(owner, PREF_DEVOUR, 1, 1), "the order changes")
	TEST_ASSERT_EQUAL(pref_allows(owner, actor, PREF_DEVOUR), PREF_REFUSAL, "now the no rule comes first")
	actor.resize(0.5, animate = FALSE, uncapped = TRUE, ignore_prefs = TRUE)
	pref_set(owner, PREF_DEVOUR, PREF_YES)
	TEST_ASSERT_NULL(pref_allows(owner, actor, PREF_DEVOUR), "no rule matches a smaller actor: the setting applies")

/datum/unit_test/pref_rule_conditions_are_anded_and_negate

/datum/unit_test/pref_rule_conditions_are_anded_and_negate/Run()
	var/list/pair = rule_pair()
	var/mob/living/carbon/human/owner = pair[1]
	var/mob/living/carbon/human/actor = pair[2]
	pref_set(owner, PREF_DEVOUR, PREF_NO)
	var/list/rule = list(PRK_VERDICT = PREF_YES, PRK_CONDITIONS = list(
		list(PRK_KIND = PRC_SIZE_REL, PRK_NEGATE = 0, PRK_ARG = PRA_LARGER, PRK_AMOUNT = 0),
		list(PRK_KIND = PRC_ACTOR_KIND, PRK_NEGATE = 1, PRK_ARG = PRA_PLAYER, PRK_AMOUNT = 0)))
	TEST_ASSERT_NULL(pref_rule_add(owner, PREF_DEVOUR, rule), "a two-condition rule is added")
	TEST_ASSERT_NULL(pref_allows(owner, actor, PREF_DEVOUR), "larger and not a player (the test body has no key): both hold, the rule allows")
	pref_rule_replace(owner, PREF_DEVOUR, 1, test_pref_rule(PREF_YES, PRC_ACTOR_KIND, PRA_PLAYER))
	TEST_ASSERT_EQUAL(pref_allows(owner, actor, PREF_DEVOUR), PREF_REFUSAL, "one failing condition fails the rule: the setting (no) applies")
	pref_rule_replace(owner, PREF_DEVOUR, 1, test_pref_rule(PREF_YES, PRC_SIZE_UNDER, null, 100, TRUE))
	TEST_ASSERT_NULL(pref_allows(owner, actor, PREF_DEVOUR), "not under 100 percent: a negated condition holds when the plain one does not")

/datum/unit_test/pref_rule_global_before_specific

/datum/unit_test/pref_rule_global_before_specific/Run()
	var/list/pair = rule_pair()
	var/mob/living/carbon/human/owner = pair[1]
	var/mob/living/carbon/human/actor = pair[2]
	pref_set(owner, PREF_DEVOUR, PREF_YES)
	pref_set(owner, PREF_DIGEST, PREF_YES)
	pref_rule_add(owner, PREF_DEVOUR, test_pref_rule(PREF_YES, PRC_SIZE_REL, PRA_LARGER))
	pref_rule_add(owner, PREF_RULES_GLOBAL, test_pref_rule(PREF_NO, PRC_SIZE_REL, PRA_LARGER))
	TEST_ASSERT_EQUAL(pref_allows(owner, actor, PREF_DEVOUR), PREF_REFUSAL, "the global rule is checked before the mechanic's own")
	TEST_ASSERT_EQUAL(pref_allows(owner, actor, PREF_DIGEST), PREF_REFUSAL, "and it covers every mechanic")

/datum/unit_test/pref_rule_caps_and_validation

/datum/unit_test/pref_rule_caps_and_validation/Run()
	var/mob/living/carbon/human/owner = allocate(/mob/living/carbon/human, test_floor())
	for(var/i in 1 to PREF_MAX_RULES)
		TEST_ASSERT_NULL(pref_rule_add(owner, PREF_DEVOUR, test_pref_rule(PREF_NO, PRC_SIZE_REL, PRA_LARGER)), "rule [i] fits")
	TEST_ASSERT(!isnull(pref_rule_add(owner, PREF_DEVOUR, test_pref_rule(PREF_NO, PRC_SIZE_REL, PRA_LARGER))), "the ninth rule of a mechanic is refused")
	for(var/i in 1 to PREF_MAX_GLOBAL_RULES)
		TEST_ASSERT_NULL(pref_rule_add(owner, PREF_RULES_GLOBAL, test_pref_rule(PREF_NO, PRC_ACTOR_KIND, PRA_AI)), "global rule [i] fits")
	TEST_ASSERT(!isnull(pref_rule_add(owner, PREF_RULES_GLOBAL, test_pref_rule(PREF_NO, PRC_ACTOR_KIND, PRA_AI))), "the ninth global rule is refused")
	var/list/five = list(PRK_VERDICT = PREF_NO, PRK_CONDITIONS = list())
	for(var/i in 1 to PREF_MAX_CONDITIONS + 1)
		five[PRK_CONDITIONS] += list(list(PRK_KIND = PRC_ACTOR_KIND, PRK_NEGATE = 0, PRK_ARG = PRA_AI, PRK_AMOUNT = 0))
	TEST_ASSERT(!isnull(pref_rule_add(owner, PREF_DIGEST, five)), "a rule with five conditions is refused")
	TEST_ASSERT(!isnull(pref_rule_add(owner, PREF_DIGEST, test_pref_rule(PREF_NO, "free_text", "anything"))), "an unknown condition kind is refused")
	TEST_ASSERT(!isnull(pref_rule_add(owner, PREF_DIGEST, test_pref_rule(PREF_NO, PRC_SIZE_REL, "huge"))), "an argument outside the menu is refused")
	TEST_ASSERT(!isnull(pref_rule_add(owner, "no_such_mechanic", test_pref_rule(PREF_NO, PRC_ACTOR_KIND, PRA_AI))), "an unknown mechanic is refused")

/datum/unit_test/pref_rule_saved_rows_are_validated

/datum/unit_test/pref_rule_saved_rows_are_validated/Run()
	var/datum/record/vore_prefs/R = allocate(/datum/record/vore_prefs)
	var/list/json = list(
		"pref_rules" = list(PREF_DEVOUR = list(test_pref_rule(PREF_NO, PRC_SIZE_REL, PRA_LARGER), list("junk" = 1), test_pref_rule(7, PRC_SIZE_REL, PRA_LARGER)), "bogus" = list(test_pref_rule(PREF_NO, PRC_SIZE_REL, PRA_LARGER))),
		"pref_global_rules" = list("not a rule", test_pref_rule(PREF_NO, PRC_MY_STATE, PRA_DEAD)))
	pref_decode(R, json)
	TEST_ASSERT_EQUAL(length(pref_rules_of(R, PREF_DEVOUR)), 1, "only the valid row of the mechanic loads")
	TEST_ASSERT_EQUAL(length(pref_rules_of(R, PREF_RULES_GLOBAL)), 1, "only the valid global row loads")
	TEST_ASSERT_NULL(R.pref_rules["bogus"], "a list for an unknown mechanic is dropped")
	var/datum/record/vore_prefs/again = allocate(/datum/record/vore_prefs)
	pref_decode(again, json_decode(json_encode(pref_encode(R))))
	TEST_ASSERT_EQUAL(length(pref_rules_of(again, PREF_DEVOUR)), 1, "rules survive an encode, JSON and decode round trip")
	TEST_ASSERT_EQUAL(pref_rules_of(again, PREF_DEVOUR)[1][PRK_VERDICT], PREF_NO, "with their verdict")

/datum/unit_test/pref_rule_old_save_has_no_rules

/datum/unit_test/pref_rule_old_save_has_no_rules/Run()
	var/datum/vore_preferences/save = allocate(/datum/vore_preferences)
	var/list/old = save.patch_version(list("version" = 3, "devourable" = FALSE), 3)
	var/datum/record/vore_prefs/R = allocate(/datum/record/vore_prefs)
	pref_decode(R, old)
	TEST_ASSERT_EQUAL(pref_setting_of(R, pref_mechanic_of(PREF_DEVOUR)), PREF_NO, "the old on/off loads as the setting")
	TEST_ASSERT_NULL(R.pref_rules, "with no rules")
	TEST_ASSERT_NULL(R.pref_global_rules, "and no global rules")

/datum/unit_test/pref_rule_both_sides_must_agree

/datum/unit_test/pref_rule_both_sides_must_agree/Run()
	var/list/pair = rule_pair()
	var/mob/living/carbon/human/owner = pair[1]
	var/mob/living/carbon/human/actor = pair[2]
	pref_set(owner, PREF_FEED, PREF_YES)
	pref_set(actor, PREF_FEED, PREF_YES)
	TEST_ASSERT_NULL(pref_allows(owner, actor, PREF_FEED), "both settings allow it")
	pref_rule_add(actor, PREF_FEED, test_pref_rule(PREF_NO, PRC_MY_ROLE, PRA_PRED))
	TEST_ASSERT_EQUAL(pref_allows(owner, actor, PREF_FEED, PREF_ROLE_PREY), PREF_REFUSAL, "the actor's own rule, with the roles swapped, refuses")

/datum/unit_test/pref_rule_teshari_against_human

/datum/unit_test/pref_rule_teshari_against_human/Run()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/owner = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/tesh = allocate(/mob/living/carbon/human, T, SPECIES_TESHARI)
	var/mob/living/carbon/human/human = allocate(/mob/living/carbon/human, T)
	pref_set(owner, PREF_DEVOUR, PREF_YES)
	pref_rule_add(owner, PREF_DEVOUR, test_pref_rule(PREF_NO, PRC_SIZE_REL, PRA_SMALLER))
	TEST_ASSERT_EQUAL(pref_allows(owner, tesh, PREF_DEVOUR), PREF_REFUSAL, "a Teshari is smaller than a human: the rule refuses")
	TEST_ASSERT_NULL(pref_allows(owner, human, PREF_DEVOUR), "a human of the same size is not smaller")
	pref_rule_replace(owner, PREF_DEVOUR, 1, test_pref_rule(PREF_NO, PRC_ACTOR_SPECIES, list(SPECIES_TESHARI)))
	TEST_ASSERT_EQUAL(pref_allows(owner, tesh, PREF_DEVOUR), PREF_REFUSAL, "a species rule names the Teshari")
	TEST_ASSERT_NULL(pref_allows(owner, human, PREF_DEVOUR), "and not the human")

/datum/unit_test/pref_rule_ai_actor_condition

/datum/unit_test/pref_rule_ai_actor_condition/Run()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/owner = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/other = allocate(/mob/living/carbon/human, T)
	var/mob/living/simple_mob/animal/passive/mouse/animal = allocate(/mob/living/simple_mob/animal/passive/mouse, T)
	pref_set(owner, PREF_DEVOUR, PREF_YES)
	pref_rule_add(owner, PREF_DEVOUR, test_pref_rule(PREF_NO, PRC_ACTOR_KIND, PRA_AI))
	TEST_ASSERT_EQUAL(pref_allows(owner, animal, PREF_DEVOUR), PREF_REFUSAL, "an AI-driven animal is refused by the AI rule")
	TEST_ASSERT_EQUAL(pref_allows(owner, other, PREF_DEVOUR), PREF_REFUSAL, "a body no player drives counts as AI")
	pref_rule_replace(owner, PREF_DEVOUR, 1, test_pref_rule(PREF_NO, PRC_ACTOR_KIND, PRA_PLAYER))
	TEST_ASSERT_NULL(pref_allows(owner, animal, PREF_DEVOUR), "a rule about players does not touch the animal")

/datum/unit_test/pref_rule_editor_actions_and_words

/datum/unit_test/pref_rule_editor_actions_and_words/Run()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	var/datum/preference_editor/vore_rules/editor = GLOB.preference_editors_by_key["vore_rules"]
	TEST_ASSERT_NOTNULL(editor, "the rules editor is registered")
	var/list/rule = test_pref_rule(PREF_NO, PRC_SIZE_REL, PRA_LARGER, 150)
	rule[PRK_CONDITIONS] += list(list(PRK_KIND = PRC_ACTOR_KIND, PRK_NEGATE = 1, PRK_ARG = PRA_PLAYER, PRK_AMOUNT = 0))
	TEST_ASSERT_EQUAL(editor.apply_action(H, "rule_save", list("key" = PREF_DEVOUR, "index" = 0, "rule" = rule)), PREF_UPDATE_ACCEPTED, "a rule sent by the window is saved")
	var/list/saved = pref_rules_of(H.vore_prefs, PREF_DEVOUR)
	TEST_ASSERT_EQUAL(length(saved), 1, "it is in the list")
	TEST_ASSERT_EQUAL(pref_rule_sentence(saved[1]), "Refuse when their size is at least 150% of mine and it is not true that they are a player.", "and reads as a sentence")
	TEST_ASSERT_EQUAL(editor.apply_action(H, "rule_save", list("key" = PREF_DEVOUR, "index" = 0, "rule" = list("junk" = 1))), PREF_UPDATE_REJECTED, "a malformed rule is refused")
	TEST_ASSERT_EQUAL(editor.apply_action(H, "set_setting", list("mechanic" = PREF_DIGEST, "setting" = 7)), PREF_UPDATE_REJECTED, "a setting outside yes, no and ask is refused")
	TEST_ASSERT_EQUAL(editor.apply_action(H, "set_setting", list("mechanic" = PREF_DIGEST, "setting" = PREF_NO)), PREF_UPDATE_ACCEPTED, "a setting is set")
	TEST_ASSERT_EQUAL(pref_setting(H, PREF_DIGEST), PREF_NO, "on the live record")
	TEST_ASSERT_EQUAL(editor.apply_action(H, "rule_remove", list("key" = PREF_DEVOUR, "index" = 1)), PREF_UPDATE_ACCEPTED, "a rule is removed")
	TEST_ASSERT_EQUAL(length(pref_rules_of(H.vore_prefs, PREF_DEVOUR)), 0, "the list is empty again")
	TEST_ASSERT_NULL(H.vore_prefs.pref_rules, "and the record holds no empty list")

/datum/unit_test/pref_names_lists_and_condition

/datum/unit_test/pref_names_lists_and_condition/Run()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/owner = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/friend = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/stranger = allocate(/mob/living/carbon/human, T)
	friend.set_real_name("Casey Friend")
	stranger.set_real_name("Robin Stranger")
	pref_set(owner, PREF_DEVOUR, PREF_NO)
	TEST_ASSERT_NULL(pref_name_add(owner, PREF_LIST_ALLOW, pref_name_of(friend)), "a name is added")
	TEST_ASSERT(!isnull(pref_name_add(owner, PREF_LIST_ALLOW, "casey FRIEND")), "the same name in other case is refused")
	TEST_ASSERT(!isnull(pref_name_add(owner, "bogus", "x")), "an unknown list is refused")
	TEST_ASSERT(!isnull(pref_name_add(owner, PREF_LIST_ALLOW, "")), "an empty name is refused")
	pref_rule_add(owner, PREF_DEVOUR, test_pref_rule(PREF_YES, PRC_ON_LIST, PRA_ALLOW_LIST))
	TEST_ASSERT_NULL(pref_allows(owner, friend, PREF_DEVOUR), "a character on the allow list is allowed by its rule")
	TEST_ASSERT_EQUAL(pref_allows(owner, stranger, PREF_DEVOUR), PREF_REFUSAL, "one not on it meets the setting")
	pref_name_add(owner, PREF_LIST_BLOCK, pref_name_of(stranger))
	pref_set(owner, PREF_DEVOUR, PREF_YES)
	pref_rule_replace(owner, PREF_DEVOUR, 1, test_pref_rule(PREF_NO, PRC_ON_LIST, PRA_BLOCK_LIST))
	TEST_ASSERT_EQUAL(pref_allows(owner, stranger, PREF_DEVOUR), PREF_REFUSAL, "a character on the block list is refused")
	TEST_ASSERT_NULL(pref_allows(owner, friend, PREF_DEVOUR), "and others are not")
	for(var/i in 1 to PREF_MAX_NAMES + 5)
		pref_name_add(owner, PREF_LIST_ALLOW, "Name [i]")
	TEST_ASSERT_EQUAL(length(pref_names_of(owner.vore_prefs, PREF_LIST_ALLOW)), PREF_MAX_NAMES, "a list stops at its cap")
	var/datum/record/vore_prefs/again = allocate(/datum/record/vore_prefs)
	pref_decode(again, json_decode(json_encode(pref_encode(owner.vore_prefs))))
	TEST_ASSERT_EQUAL(length(pref_names_of(again, PREF_LIST_ALLOW)), PREF_MAX_NAMES, "the lists survive a save and load")
	TEST_ASSERT_NULL(pref_name_remove(owner, PREF_LIST_BLOCK, 1), "a name is removed")
	TEST_ASSERT_EQUAL(length(pref_names_of(owner.vore_prefs, PREF_LIST_BLOCK)), 0, "and the list is empty")

/datum/unit_test/pref_ask_counts_as_no_until_agreed

/datum/unit_test/pref_ask_counts_as_no_until_agreed/Run()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/owner = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/player = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/body = allocate(/mob/living/carbon/human, T)
	bind_player(player, "asktester", as_ckey = TRUE)
	pref_set(owner, PREF_DEVOUR, PREF_ASK)
	pref_set(owner, PREF_STUMBLE_VORE, PREF_ASK)
	TEST_ASSERT_EQUAL(pref_setting(owner, PREF_DEVOUR), PREF_ASK, "the setting holds Ask")
	TEST_ASSERT_EQUAL(pref_allows(owner, body, PREF_DEVOUR), PREF_REFUSAL, "Ask counts as no for a body no player drives")
	TEST_ASSERT_EQUAL(pref_allows(owner, player, PREF_DEVOUR), PREF_REFUSAL, "and for a player until the owner agrees (nobody is at the keyboard here to ask)")
	TEST_ASSERT_EQUAL(pref_allows(owner, player, PREF_STUMBLE_VORE), PREF_REFUSAL, "an accidental mechanic never asks")
	var/list/explain = list()
	pref_allows(owner, player, PREF_DEVOUR, PREF_ROLE_NONE, explain)
	TEST_ASSERT(length(explain) > 0, "the tester says what it would do")
	COOLDOWN_KEYED_START(owner.vore_prefs, pref_grants, pref_ask_key(player, PREF_DEVOUR), PREF_ASK_GRANT_TIME)
	TEST_ASSERT_NULL(pref_allows(owner, player, PREF_DEVOUR), "an agreed grant allows that player the mechanic")
	TEST_ASSERT_NULL(pref_allows(owner, player, PREF_DIGEST), "a different mechanic keeps its own setting")
	TEST_ASSERT_EQUAL(pref_allows(owner, body, PREF_DEVOUR), PREF_REFUSAL, "and nobody else")
	var/list/saved = pref_encode(owner.vore_prefs)
	TEST_ASSERT(!("pref_grants" in saved), "a grant is never saved")
	var/datum/preference_editor/vore_rules/editor = GLOB.preference_editors_by_key["vore_rules"]
	TEST_ASSERT_EQUAL(editor.apply_action(owner, "set_setting", list("mechanic" = PREF_STUMBLE_VORE, "setting" = PREF_ASK)), PREF_UPDATE_REJECTED, "the panel does not offer Ask on an accidental mechanic")
	TEST_ASSERT_EQUAL(editor.apply_action(owner, "set_setting", list("mechanic" = PREF_DIGEST, "setting" = PREF_ASK)), PREF_UPDATE_ACCEPTED, "but does on a deliberate one")
	// Giving a body a key made a ghost for it: the test cleans that up.
	bind_player(player, null, as_ckey = TRUE)
	for(var/mob/observer/dead/ghost in T)
		qdel(ghost)
