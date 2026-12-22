
/proc/iscultist(mob/player) as num
	if(!antag_cult() || !player.mind)
		return 0
	if(player.mind in antag_cult().current_antagonists)
		return 1

/datum/antagonist/cultist
	id = MODE_CULTIST
	role_text = "Cultist"
	role_text_plural = "Cultists"
	bantype = "cultist"
	restricted_jobs = list(JOB_CHAPLAIN)
	avoid_silicons = TRUE
	protected_jobs = list(JOB_SECURITY_OFFICER, JOB_WARDEN, JOB_DETECTIVE, JOB_INTERNAL_AFFAIRS_AGENT, JOB_HEAD_OF_SECURITY, JOB_SITE_MANAGER)
	roundstart_restricted = list(JOB_INTERNAL_AFFAIRS_AGENT, JOB_HEAD_OF_SECURITY, JOB_SITE_MANAGER)
	role_type = BE_CULTIST
	feedback_tag = "cult_objective"
	antag_indicator = "cult"
	welcome_text = "You have a talisman in your possession; one that will help you start the cult on this station. Use it well and remember - there are others."
	antag_sound = 'sound/effects/antag_notice/cult_alert.ogg'
	victory_text = "The cult wins! It has succeeded in serving its dark masters!"
	loss_text = "The staff managed to stop the cult!"
	victory_feedback_tag = "win - cult win"
	loss_feedback_tag = "loss - staff stopped the cult"
	flags = ANTAG_SUSPICIOUS | ANTAG_RANDSPAWN | ANTAG_VOTABLE
	hard_cap = 5
	hard_cap_round = 6
	initial_spawn_req = 4
	initial_spawn_target = 6
	antaghud_indicator = "hudcultist"

	var/allow_narsie = 1 as num
	var/datum/mind/sacrifice_target
	var/list/startwords //: list(text)
	var/static/list/allwords = list("travel","self","see","hell","blood","join","tech","destroy", "other", "hide") //: list(text)
	var/list/sacrificed //: list(/mob|/datum/mind)
	var/list/harvested //: list(/datum/mind)

CAPABILITIES(/datum/antagonist/cultist)
	per_type(nameof(startwords), PROC_REF(build_startwords), copy_on_write = TRUE)
	ref_many(nameof(harvested), /datum/mind)
	ref_one(nameof(sacrifice_target))

/datum/antagonist/cultist/New()
	..()

/datum/antagonist/cultist/create_global_objectives()

	if(!..())
		return

	rel_clear(src, nameof(global_objectives))
	if(prob(50))
		rel_add(src, nameof(global_objectives), new /datum/objective/cult/survive)
	else
		rel_add(src, nameof(global_objectives), new /datum/objective/cult/eldergod)

	var/datum/objective/cult/sacrifice/sacrifice = new()
	sacrifice.find_target()
	rel_set(src, nameof(sacrifice_target), sacrifice.target)
	rel_add(src, nameof(global_objectives), sacrifice)

/datum/antagonist/cultist/equip(mob/living/carbon/human/player)

	if(!..())
		return 0

	var/obj/item/paper/talisman/supply/T = new(get_turf(player))
	var/list/slots /*: list(text = text) */ = list (
		"backpack" = SLOT_ID_IN_BACKPACK,
		"left pocket" = SLOT_ID_POCKET_L,
		"right pocket" = SLOT_ID_POCKET_R,
		"left hand" = SLOT_ID_HAND_L,
		"right hand" = SLOT_ID_HAND_R,
	)
	for(var/slot in slots)
		player.equip_to_slot(T, slot)
		if(T.loc == player)
			break
	var/obj/item/storage/S = locate_within(player, /obj/item/storage)
	if(S && istype(S))
		T.forceMove(S)

/datum/antagonist/cultist/greet(datum/mind/player)
	if(!..())
		return 0
	grant_runeword(player.current)

/datum/antagonist/cultist/proc/grant_runeword(mob/living/carbon/human/cult_mob, word) as null

	if (!word)
		if(startwords.len > 0)
			word=pick(startwords)
			remove_startwords(word)
		else
			word = pick(allwords)

	// Ensure runes are randomized.
	if(!GLOB.cultwords["travel"])
		runerandom()

	var/wordexp = "[GLOB.cultwords[word]] is [word]..."
	to_chat(cult_mob, span_warning("You remember one thing from the dark teachings of your master... [wordexp]"))
	cult_mob.mind.store_memory("You remember that <B>[wordexp]</B>", 0, 0)

/datum/antagonist/cultist/remove_antagonist(datum/mind/player, show_message as num, implanted as num)
	. = ..()
	if(!.)
		return 0
	to_chat(player.current, span_danger("An unfamiliar white light flashes through your mind, cleansing the taint of the dark-one and the memories of your time as his servant with it."), type = MESSAGE_TYPE_INFO)
	player.set_memory("")
	if(show_message)
		player.current.visible_message(span_large("[player.current] looks like they just reverted to their old faith!"))
	if(player.current && !istype(player.current, /mob/living/simple_mob/construct))
		player.current.remove_language(LANGUAGE_CULT)

/datum/antagonist/cultist/add_antagonist(datum/mind/player)
	. = ..()
	if(.)
		to_chat(player, "You catch a glimpse of the Realm of Nar-Sie, the Geometer of Blood. You now see how flimsy the world is, you see that it should be open to the knowledge of That Which Waits. Assist your new compatriots in their dark dealings. Their goals are yours, and yours are theirs. You serve the Dark One above all else. Bring It back.")
		if(player.current && !istype(player.current, /mob/living/simple_mob/construct))
			player.current.add_language(LANGUAGE_CULT)

/datum/antagonist/cultist/can_become_antag(datum/mind/player)
	if(!..())
		return 0
	for(var/obj/item/implant/loyalty/L in player.current)
		if(L && (L.imp_in() == player.current))
			return 0
	return 1

/// Sacrifice target (a relation view).
/datum/antagonist/cultist/proc/sacrifice_target() as /datum/mind
	return sacrifice_target

/// The /datum/antagonist/cultist template, from the antag system (relations proposal wave 4: a lookup, not a stored global).
/proc/antag_cult() as /datum/antagonist/cultist
	return SSantag?.all_antag_types[MODE_CULTIST]

/datum/antagonist/cultist/proc/build_startwords() as /list /*returns: list(text)*/
	return list("blood","join","self","hell")
