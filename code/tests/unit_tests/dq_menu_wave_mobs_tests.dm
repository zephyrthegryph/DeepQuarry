// The menu removal's mob wave: a mob's own menu-only ops are abilities (menu(button =, bind =), the Abilities tab and a keybinding of their
// own; its settings in the General section), what one does to another mob is an op among that mob's Inspect actions, and a mob's own verbs
// are not listed as things to do to it.

/datum/unit_test/dq_menu_wave_mobs
	abstract_type = /datum/unit_test/dq_menu_wave_mobs

/datum/unit_test/dq_menu_wave_mobs/Run()
	test_driver_begin()
	run_gate()
	test_driver_end()

/datum/unit_test/dq_menu_wave_mobs/proc/run_gate()
	return

/// The keybinding an own op's menu(bind =) names: it exists, unbound by default, and runs the op by key.
/datum/unit_test/dq_menu_wave_mobs/proc/check_keybinding(key)
	var/datum/keybinding/binding = GLOB.keybindings["ability_[key]"]
	TEST_ASSERT_NOTNULL(binding, "[key] has a keybinding of its own")
	TEST_ASSERT_EQUAL(binding?.command, ".use-ability [key]", "which runs the op by its key")

/// A simple mob's power (the bear's berserk) is an ability in the species section, with its own keybinding, and using it berserks the bear.
/datum/unit_test/dq_menu_wave_mobs/own_power

/datum/unit_test/dq_menu_wave_mobs/own_power/run_gate()
	var/mob/living/simple_mob/animal/space/bear/B = allocate(/mob/living/simple_mob/animal/space/bear, test_floor())
	B.sync_op_abilities()
	var/datum/action/op_ability/entry = dq_op_entry(B, "berserk")
	TEST_ASSERT_NOTNULL(entry, "berserk is one of the bear's abilities")
	var/list/row = ability_entry_data(entry, 1)
	TEST_ASSERT_EQUAL(row["name"], "Berserk", "named by its button")
	TEST_ASSERT_EQUAL(row["category"], ABILITY_CATEGORY_SPECIES, "a power is in the species section")
	TEST_ASSERT(istext(row["desc"]) && length(row["desc"]), "with the old verb's description")
	check_keybinding("berserk")
	TEST_ASSERT(entry.Trigger(), "using the ability performs the op")
	TEST_ASSERT(B.has_body_effect(/datum/body_effect/berserk), "and the bear is berserk")

/// A human's setting (pull punches) is an ability in the General section, keybound, and using it toggles the setting; a power the human does not
/// have (a changeling's evolution menu) is not listed for a player.
/datum/unit_test/dq_menu_wave_mobs/general_setting

/datum/unit_test/dq_menu_wave_mobs/general_setting/run_gate()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, test_floor())
	H.sync_op_abilities()
	var/datum/action/op_ability/entry = dq_op_entry(H, "pull_punches")
	TEST_ASSERT_NOTNULL(entry, "pulling punches is one of the human's abilities")
	TEST_ASSERT_EQUAL(entry?.ability_category, ABILITY_CATEGORY_GENERAL, "in the General section")
	check_keybinding("pull_punches")
	TEST_ASSERT(!has_trait_from(H, TRAIT_NONLETHAL_BLOWS, ACTION_TRAIT), "a fresh human hits as hard as they can")
	TEST_ASSERT(entry.Trigger(), "using the ability performs the op")
	TEST_ASSERT(has_trait_from(H, TRAIT_NONLETHAL_BLOWS, ACTION_TRAIT), "and the human pulls their punches")
	var/datum/action/op_ability/sleep_entry = dq_op_entry(H, "mob_sleep")
	TEST_ASSERT_EQUAL(sleep_entry?.ability_category, ABILITY_CATEGORY_GENERAL, "sleep is a General ability too")
	// The ordering keeps the General section after the powers: a species ability takes a hotkey slot before a setting does.
	TEST_ASSERT(ability_category_rank(ABILITY_CATEGORY_GENERAL) > ability_category_rank(ABILITY_CATEGORY_SPECIES), "settings are listed after powers")
	// What a player's list leaves out: the own ops a requirement hides now.
	var/list/shown = H.op_own_shown_keys()
	TEST_ASSERT(shown["pull_punches"], "the own menu shows pulling punches")
	TEST_ASSERT(!shown["ling_evolution"], "and not a changeling's evolution menu to someone who is not one")
	TEST_ASSERT(!shown["hardsuit_interface"], "nor the hardsuit interface outside a suit")

/// The animal's gurgle toggle (an old verb on the animal) is an op among its Inspect actions for the human beside it, and works; the animal's
/// own verbs are not listed for the human, and the menu will not run one.
/datum/unit_test/dq_menu_wave_mobs/converted_mob_verb

/datum/unit_test/dq_menu_wave_mobs/converted_mob_verb/run_gate()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/H = allocate(/mob/living/carbon/human, T)
	var/mob/living/simple_mob/animal = allocate(/mob/living/simple_mob, T)
	animal.init_vore(TRUE)
	var/obj/belly/belly = vore_selected_of(animal)
	TEST_ASSERT_NOTNULL(belly, "the animal has a selected belly")
	var/list/row = dq_inspect_row(inspect_action_rows(H, animal), "toggle_animal_gurgle")
	TEST_ASSERT(row && row["enabled"], "the gurgle toggle is one of the animal's Inspect actions: [json_encode(row)]")
	var/fancy = belly.fancy_vore
	TEST_ASSERT(run_chosen_op(H, animal, "toggle_animal_gurgle"), "picking it runs the op")
	TEST_ASSERT_EQUAL(belly.fancy_vore, !fancy, "and switches the belly's sounds")
	TEST_ASSERT(length(animal.verbs), "the animal has verbs of its own (its nom, its trash eating)")
	TEST_ASSERT_EQUAL(length(inspect_actions_data(H, animal)["verbs"]), 0, "but they are not listed as things to do to it")
	TEST_ASSERT(!inspect_lists_verbs(H, animal), "nor may one be run from the list")
	var/mob/living/carbon/human/other = allocate(/mob/living/carbon/human, T)
	TEST_ASSERT_EQUAL(length(inspect_actions_data(H, other)["verbs"]), 0, "another human's verbs are not listed either")
