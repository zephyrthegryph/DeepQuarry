// Ask waits for the owner's answer and replays the actor's input (code/content/vore/prefs/pref_ask.dm); the allow and block lists name a
// player's character by ckey and name (code/content/vore/prefs/pref_names.dm).

/// Something a player clicks that asks the owner's devour preference about the clicker, and counts the answers.
/obj/structure/fixture_pref_ask_probe
	name = "pref ask probe"
	var/mob/living/owner_mob
	var/allowed = 0
	var/refused = 0

CAPABILITIES(/obj/structure/fixture_pref_ask_probe)
	click_on(PROC_REF(probe_click))

/obj/structure/fixture_pref_ask_probe/proc/probe_click(datum/act/input/A) as num
	if(pref_allowed(owner_mob, A.actor, PREF_DEVOUR))
		allowed++
	else
		refused++
	return TRUE

/datum/unit_test/pref_ask
	abstract_type = /datum/unit_test/pref_ask
	var/mob/living/carbon/human/owner
	var/mob/living/carbon/human/actor
	var/obj/structure/fixture_pref_ask_probe/probe
	var/turf/at

/// An owner set to Ask on devour, a player beside them, and a probe that asks the owner's preference when clicked. Both have a player key.
/datum/unit_test/pref_ask/proc/pref_ask_setup() as null
	test_driver_begin()
	test_prompts_reset()
	input_force_room(TRUE)
	at = test_floor()
	owner = allocate(/mob/living/carbon/human, at)
	actor = allocate(/mob/living/carbon/human, at)
	owner.set_real_name("Ask Owner")
	actor.set_real_name("Ask Actor")
	bind_player(owner, "prefaskowner", as_ckey = TRUE)
	bind_player(actor, "prefaskactor", as_ckey = TRUE)
	pref_set(owner, PREF_DEVOUR, PREF_ASK)
	probe = allocate(/obj/structure/fixture_pref_ask_probe, at)
	probe.owner_mob = owner

/datum/unit_test/pref_ask/proc/pref_ask_teardown() as null
	input_force_room(null)
	bind_player(owner, null, as_ckey = TRUE)
	bind_player(actor, null, as_ckey = TRUE)
	for(var/mob/observer/dead/ghost in at)
		qdel(ghost)
	test_driver_end()

/// The actor clicks `target` (the probe) as a player's client would, and the deferred question gets its moment.
/datum/unit_test/pref_ask/proc/pref_ask_click(atom/target) as null
	input_submit(new /datum/input_event/click(actor, target, at, "mapwindow.map", "left=1"))
	test_time(1)

/// Whether a chat line containing `text` reached `M`.
/datum/unit_test/pref_ask/proc/pref_ask_told(mob/M, text as text) as num
	for(var/line in test_chat_of(M))
		if(findtext(line, text))
			return TRUE
	return FALSE

/// How many chat lines containing `text` reached `M`.
/datum/unit_test/pref_ask/proc/pref_ask_told_count(mob/M, text as text) as num
	. = 0
	for(var/line in test_chat_of(M))
		if(findtext(line, text))
			. += 1

/// A yes replays the click: the action happens with no second input, the replay asks nothing, and the grant outlives the action's own later check.
/datum/unit_test/pref_ask/yes_replays

/datum/unit_test/pref_ask/yes_replays/Run()
	pref_ask_setup()
	pref_ask_click(probe)
	TEST_ASSERT_EQUAL(probe.refused, 1, "the check answers no at once")
	TEST_ASSERT_EQUAL(length(GLOB.test_prompts), 1, "and the owner is asked")
	var/datum/prompt/P = GLOB.test_prompts[1]
	TEST_ASSERT_EQUAL(P.answerer, owner, "the owner answers")
	TEST_ASSERT(pref_ask_told(actor, "Ask Owner is deciding."), "the actor is told the owner is deciding")
	TEST_ASSERT_NULL(test_prompt_answer(P, TRUE), "the owner says yes")
	TEST_ASSERT_EQUAL(probe.allowed, 1, "the click ran again by itself, and the check passed")
	TEST_ASSERT_EQUAL(length(GLOB.test_prompts), 1, "the replay asked nothing")
	TEST_ASSERT(!pref_ask_told(actor, "You can try again now."), "the actor is not told to try again")
	test_time(30 SECONDS)
	TEST_ASSERT(pref_allowed(owner, actor, PREF_DEVOUR), "a check at the end of the action, 30 s later, passes inside the grant")
	TEST_ASSERT_EQUAL(length(GLOB.test_prompts), 1, "and asks nothing")
	pref_ask_teardown()

/// A yes after the actor took something else in hand does not replay the click (it could now be an attack): the actor may try again.
/datum/unit_test/pref_ask/changed_hand_not_replayed

/datum/unit_test/pref_ask/changed_hand_not_replayed/Run()
	pref_ask_setup()
	pref_ask_click(probe)
	var/datum/prompt/P = GLOB.test_prompts[1]
	actor.put_in_active_hand(allocate(/obj/item/pen, at))
	TEST_ASSERT_NULL(test_prompt_answer(P, TRUE), "the owner says yes")
	TEST_ASSERT_EQUAL(probe.allowed, 0, "the click was not replayed")
	TEST_ASSERT(pref_ask_told(actor, "Ask Owner agreed. You can try again now."), "the actor is told they may try again")
	TEST_ASSERT(pref_allowed(owner, actor, PREF_DEVOUR), "and the grant holds for that try")
	pref_ask_teardown()

/// A no grants nothing, replays nothing and tells the actor once.
/datum/unit_test/pref_ask/no_declines

/datum/unit_test/pref_ask/no_declines/Run()
	pref_ask_setup()
	pref_ask_click(probe)
	var/datum/prompt/P = GLOB.test_prompts[1]
	TEST_ASSERT_NULL(test_prompt_answer(P, FALSE), "the owner says no")
	TEST_ASSERT_EQUAL(probe.allowed, 0, "nothing was replayed")
	TEST_ASSERT(!pref_allowed(owner, actor, PREF_DEVOUR), "nothing was granted")
	TEST_ASSERT_EQUAL(pref_ask_told_count(actor, "Ask Owner declined."), 1, "the actor is told once")
	pref_ask_click(probe)
	TEST_ASSERT_EQUAL(length(GLOB.test_prompts), 1, "trying again at once asks nothing (the ask cooldown)")
	pref_ask_teardown()

/// No answer before the timeout is a no: nothing granted or replayed, and the actor is told once.
/datum/unit_test/pref_ask/timeout_declines

/datum/unit_test/pref_ask/timeout_declines/Run()
	pref_ask_setup()
	pref_ask_click(probe)
	TEST_ASSERT_EQUAL(length(GLOB.test_prompts), 1, "the owner is asked")
	test_time(PREF_ASK_TIMEOUT + 1 SECOND)
	var/datum/prompt/P = GLOB.test_prompts[1]
	TEST_ASSERT_EQUAL(P.outcome, REQ_TIMED_OUT, "the question timed out")
	TEST_ASSERT_EQUAL(probe.allowed, 0, "an unanswered question replays nothing")
	TEST_ASSERT(!pref_allowed(owner, actor, PREF_DEVOUR), "and grants nothing")
	TEST_ASSERT_EQUAL(pref_ask_told_count(actor, "Ask Owner declined."), 1, "the actor is told once that the owner declined")
	pref_ask_teardown()

/// A second try while the question is open opens no second prompt, says nothing new, and does not replace the action kept for the first.
/datum/unit_test/pref_ask/second_try_while_open

/datum/unit_test/pref_ask/second_try_while_open/Run()
	pref_ask_setup()
	var/obj/structure/fixture_pref_ask_probe/other = allocate(/obj/structure/fixture_pref_ask_probe, at)
	other.owner_mob = owner
	pref_ask_click(probe)
	test_chat_clear()
	pref_ask_click(other)
	TEST_ASSERT_EQUAL(other.refused, 1, "the second try is refused like the first")
	TEST_ASSERT_EQUAL(length(GLOB.test_prompts), 1, "and opens no second prompt")
	TEST_ASSERT(!pref_ask_told(actor, "is deciding"), "and says nothing new")
	TEST_ASSERT_NULL(test_prompt_answer(GLOB.test_prompts[1], TRUE), "the owner says yes")
	TEST_ASSERT_EQUAL(probe.allowed, 1, "the first try is the one replayed")
	TEST_ASSERT_EQUAL(other.allowed, 0, "not the second")
	pref_ask_teardown()

/// A mechanic that happens by accident never asks: Ask is no there, and no prompt opens.
/datum/unit_test/pref_ask/accidental_is_no

/datum/unit_test/pref_ask/accidental_is_no/Run()
	pref_ask_setup()
	pref_set(owner, PREF_STUMBLE_VORE, PREF_ASK)
	TEST_ASSERT(!pref_allowed(owner, actor, PREF_STUMBLE_VORE), "an accidental mechanic treats Ask as no")
	test_time(1)
	TEST_ASSERT_EQUAL(length(GLOB.test_prompts), 0, "and asks nobody")
	pref_ask_teardown()

/// A list entry is a player's character: the player's ckey and the character's name both match, also through the mind's key once the body has
/// no player key; a rename or another player's same-named character does not; an old name-only entry never matches; a forged add is refused.
/datum/unit_test/pref_names_keyed_by_ckey

/datum/unit_test/pref_names_keyed_by_ckey/Run()
	var/turf/T = test_floor()
	var/mob/living/carbon/human/owner = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/friend = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/impostor = allocate(/mob/living/carbon/human, T)
	var/mob/living/carbon/human/nobody = allocate(/mob/living/carbon/human, T)
	friend.set_real_name("Casey Friend")
	impostor.set_real_name("Casey Friend")
	nobody.set_real_name("Robin Nobody")
	bind_player(friend, "prefnamesfriend", as_ckey = TRUE)
	var/datum/mind/impostor_mind = allocate(/datum/mind, "Pref Names Impostor")
	impostor_mind.transfer_to(impostor)
	TEST_ASSERT_EQUAL(pref_player_ckey(friend), "prefnamesfriend", "a body's player is its key")
	TEST_ASSERT_EQUAL(pref_player_ckey(impostor), "prefnamesimpostor", "or its mind's key")
	TEST_ASSERT_NULL(pref_player_ckey(nobody), "and a body no player owns has none")

	TEST_ASSERT_NULL(pref_name_add(owner, PREF_LIST_ALLOW, friend), "a character is added")
	TEST_ASSERT(!isnull(pref_name_add(owner, PREF_LIST_ALLOW, friend)), "the same character again is refused")
	TEST_ASSERT(!isnull(pref_name_add(owner, PREF_LIST_ALLOW, nobody)), "a body no player owns is refused")
	TEST_ASSERT(!isnull(pref_name_add(owner, "bogus", friend)), "an unknown list is refused")
	TEST_ASSERT(pref_name_listed(owner.vore_prefs, PREF_LIST_ALLOW, friend), "the character is on the list")
	TEST_ASSERT(!pref_name_listed(owner.vore_prefs, PREF_LIST_ALLOW, impostor), "another player's character of the same name is not")
	TEST_ASSERT_NULL(pref_name_add(owner, PREF_LIST_ALLOW, impostor), "both may be listed")
	var/list/wire = pref_names_wire(owner.vore_prefs, PREF_LIST_ALLOW)
	TEST_ASSERT_EQUAL(length(wire), 2, "two rows")
	TEST_ASSERT_EQUAL(wire[1]["name"], wire[2]["name"], "shown as the same name twice")
	TEST_ASSERT(!("ckey" in wire[1]), "the panel never gets a ckey")

	// The player leaves the body (no key on it any more); the mind that is still in it keeps the character theirs.
	var/datum/mind/friend_mind = allocate(/datum/mind, "PrefNamesFriend")
	friend_mind.transfer_to(friend)
	bind_player(friend, null, as_ckey = TRUE)
	TEST_ASSERT(pref_name_listed(owner.vore_prefs, PREF_LIST_ALLOW, friend), "a listed character still matches while its player is away")
	friend.set_real_name("Casey Renamed")
	TEST_ASSERT(!pref_name_listed(owner.vore_prefs, PREF_LIST_ALLOW, friend), "a renamed character is no longer listed")
	friend.set_real_name("Casey Friend")

	// The rule condition reads the same match.
	pref_set(owner, PREF_DEVOUR, PREF_NO)
	pref_rule_add(owner, PREF_DEVOUR, test_pref_rule(PREF_YES, PRC_ON_LIST, PRA_ALLOW_LIST))
	TEST_ASSERT_NULL(pref_allows(owner, friend, PREF_DEVOUR), "a listed character is allowed by its rule")
	TEST_ASSERT_EQUAL(pref_allows(owner, nobody, PREF_DEVOUR), PREF_REFUSAL, "one not on it meets the setting")

	// An old save's bare names are kept as entries that need re-adding, and never match.
	var/datum/vore_preferences/save = allocate(/datum/vore_preferences)
	var/list/old = save.patch_version(list("version" = 4, "pref_block_names" = list("Casey Friend", "Robin Nobody")), 4)
	var/datum/record/vore_prefs/loaded = allocate(/datum/record/vore_prefs)
	pref_decode(loaded, old)
	var/list/block_wire = pref_names_wire(loaded, PREF_LIST_BLOCK)
	TEST_ASSERT_EQUAL(length(block_wire), 2, "the old names are kept")
	TEST_ASSERT(block_wire[1]["legacy"], "marked as needing re-adding")
	TEST_ASSERT(!pref_name_listed(loaded, PREF_LIST_BLOCK, friend), "and never match")

	// A save round trip keeps the entries; a list stops at its cap.
	var/datum/record/vore_prefs/again = allocate(/datum/record/vore_prefs)
	pref_decode(again, json_decode(json_encode(pref_encode(owner.vore_prefs))))
	TEST_ASSERT(pref_name_listed(again, PREF_LIST_ALLOW, friend), "the lists survive a save and load")
	var/list/many = list()
	for(var/i in 1 to PREF_MAX_NAMES + 5)
		many += list(list("ckey" = "player[i]", "name" = "Name [i]"))
	TEST_ASSERT_EQUAL(length(pref_name_list_clean(many)), PREF_MAX_NAMES, "a list stops at its cap")

	// The panel adds only a character it offered, by its pick token: a key, a typed name or a body nobody drives is refused.
	var/datum/preference_editor/vore_rules/editor = GLOB.preference_editors_by_key["vore_rules"]
	TEST_ASSERT_EQUAL(editor.apply_action(owner, "name_add", list("list" = PREF_LIST_BLOCK, "partner" = "prefnamesimpostor")), PREF_UPDATE_REJECTED, "a ckey is no pick")
	TEST_ASSERT_EQUAL(editor.apply_action(owner, "name_add", list("list" = PREF_LIST_BLOCK, "partner" = "Casey Friend")), PREF_UPDATE_REJECTED, "nor is a typed name")
	TEST_ASSERT_EQUAL(editor.apply_action(owner, "name_add", list("list" = PREF_LIST_BLOCK, "partner" = vore_rules_pick_token(impostor))), PREF_UPDATE_REJECTED, "nor a body no connected player drives")
	TEST_ASSERT_EQUAL(length(pref_names_of(owner.vore_prefs, PREF_LIST_BLOCK)), 0, "the block list is still empty")
	TEST_ASSERT_NULL(pref_name_remove(owner, PREF_LIST_ALLOW, 1), "an entry is removed")
	TEST_ASSERT_EQUAL(length(pref_names_of(owner.vore_prefs, PREF_LIST_ALLOW)), 1, "and one is left")

	bind_player(friend, null, as_ckey = TRUE)
	for(var/mob/observer/dead/ghost in T)
		qdel(ghost)
