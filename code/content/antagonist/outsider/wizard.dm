
/datum/antagonist/wizard
	id = MODE_WIZARD
	role_type = BE_WIZARD
	role_text = "Space Wizard"
	role_text_plural = "Space Wizards"
	bantype = JOB_WIZARD
	landmark_id = JOB_WIZARD
	welcome_text = "You will find a list of available spells in your spell book. Choose your magic arsenal carefully.<br>In your pockets you will find a teleport scroll. Use it as needed."
	flags = ANTAG_OVERRIDE_JOB | ANTAG_CLEAR_EQUIPMENT | ANTAG_CHOOSE_NAME | ANTAG_VOTABLE | ANTAG_SET_APPEARANCE
	antaghud_indicator = "hudwizard"

	hard_cap = 1
	hard_cap_round = 3
	initial_spawn_req = 1
	initial_spawn_target = 1


/datum/antagonist/wizard/New()
	..()

/datum/antagonist/wizard/create_objectives(datum/mind/wizard)

	if(!..())
		return

	var/kill
	var/escape
	var/steal
	var/hijack

	switch(rand(1,100))
		if(1 to 30)
			escape = 1
			kill = 1
		if(31 to 60)
			escape = 1
			steal = 1
		if(61 to 99)
			kill = 1
			steal = 1
		else
			hijack = 1

	if(kill)
		var/datum/objective/assassinate/kill_objective = new
		rel_set(kill_objective, nameof(kill_objective.owner), wizard)
		kill_objective.find_target()
		rel_add(wizard, nameof(wizard.objectives), kill_objective)
	if(steal)
		var/datum/objective/steal/steal_objective = new
		rel_set(steal_objective, nameof(steal_objective.owner), wizard)
		steal_objective.find_target()
		rel_add(wizard, nameof(wizard.objectives), steal_objective)
	if(escape)
		var/datum/objective/survive/survive_objective = new
		rel_set(survive_objective, nameof(survive_objective.owner), wizard)
		rel_add(wizard, nameof(wizard.objectives), survive_objective)
	if(hijack)
		var/datum/objective/hijack/hijack_objective = new
		rel_set(hijack_objective, nameof(hijack_objective.owner), wizard)
		rel_add(wizard, nameof(wizard.objectives), hijack_objective)
	return

/datum/antagonist/wizard/update_antag_mob(datum/mind/wizard)
	..()
	wizard.store_memory(span_bold("Remember:") + " do not forget to prepare your spells.")
	wizard.current.set_real_name("[pick(GLOB.wizard_first)] [pick(GLOB.wizard_second)]")
	wizard.current.name = wizard.current.real_name

/datum/antagonist/wizard/equip(mob/living/carbon/human/wizard_mob)

	if(!..())
		return 0

	wizard_mob.equip_to_slot_or_del(new /obj/item/radio/headset(wizard_mob), SLOT_ID_EAR_L)
	wizard_mob.equip_to_slot_or_del(new /obj/item/clothing/under/color/lightpurple(wizard_mob), SLOT_ID_UNIFORM)
	wizard_mob.equip_to_slot_or_del(new /obj/item/clothing/shoes/sandal(wizard_mob), SLOT_ID_SHOES)
	wizard_mob.equip_to_slot_or_del(new /obj/item/clothing/suit/wizrobe(wizard_mob), SLOT_ID_SUIT)
	wizard_mob.equip_to_slot_or_del(new /obj/item/clothing/head/wizard(wizard_mob), SLOT_ID_HEAD)
	if(wizard_mob.bio.backbag == 2) wizard_mob.equip_to_slot_or_del(new /obj/item/storage/backpack(wizard_mob), SLOT_ID_BACK)
	if(wizard_mob.bio.backbag == 3) wizard_mob.equip_to_slot_or_del(new /obj/item/storage/backpack/satchel/norm(wizard_mob), SLOT_ID_BACK)
	if(wizard_mob.bio.backbag == 4) wizard_mob.equip_to_slot_or_del(new /obj/item/storage/backpack/satchel(wizard_mob), SLOT_ID_BACK)
	if(wizard_mob.bio.backbag == 5) wizard_mob.equip_to_slot_or_del(new /obj/item/storage/backpack/messenger(wizard_mob), SLOT_ID_BACK)
	if(wizard_mob.bio.backbag == 6) wizard_mob.equip_to_slot_or_del(new /obj/item/storage/backpack/sport(wizard_mob), SLOT_ID_BACK)
	wizard_mob.equip_to_slot_or_del(new /obj/item/storage/box(wizard_mob), SLOT_ID_IN_BACKPACK)
	wizard_mob.equip_to_slot_or_del(new /obj/item/teleportation_scroll(wizard_mob), SLOT_ID_POCKET_R)
	wizard_mob.equip_to_slot_or_del(new /obj/item/spellbook(wizard_mob), SLOT_ID_HAND_R)
	return 1

/datum/antagonist/wizard/check_victory()
	var/survivor
	for(var/datum/mind/player in current_antagonists)
		if(!player.current || player.current.stat)
			continue
		survivor = 1
		break
	if(!survivor)
		feedback_set_details("round_end_result","loss - wizard killed")
		to_chat(world, span_boldannounce(span_large("The [(length(current_antagonists)>1)?"[role_text_plural] have":"[role_text] has"] been killed by the crew!")))

// Removing antag should remove spells
/datum/antagonist/wizard/remove_antagonist(datum/mind/player, show_message as num, implanted as num)
	. = ..()
	player.current.spellremove()

//To batch-remove wizard spells. Linked to mind.dm.
/mob/proc/spellremove() as null
	for(var/datum/spell/spell_to_remove in src.spell_list)
		remove_spell(spell_to_remove)

/obj/item/clothing
	var/wizard_garb = 0 as num
	///Var for attack_self chain
	var/special_handling = FALSE as num
	///Var for attack_self chain as well
	var/helmet_handling = FALSE as num

// Does this clothing slot count as wizard garb? (Combines a few checks)
/proc/is_wiz_garb(obj/item/clothing/C) as num
	return C && C.wizard_garb

/*Checks if the wizard is wearing the proper attire.
Made a proc so this is not repeated 14 (or more) times.*/
/mob/proc/wearing_wiz_garb() as num
	to_chat(src, "Silly creature, you're not a human. Only humans can cast this spell.")
	return 0

// Humans can wear clothes.
/mob/living/carbon/human/wearing_wiz_garb()
	if(!is_wiz_garb(get_equipped_item(SLOT_ID_SUIT)))
		to_chat(src, span_warning("I don't feel strong enough without my robe."))
		return 0
	if(!is_wiz_garb(get_equipped_item(SLOT_ID_SHOES)))
		to_chat(src, span_warning("I don't feel strong enough without my sandals."))
		return 0
	if(!is_wiz_garb(get_equipped_item(SLOT_ID_HEAD)))
		to_chat(src, span_warning("I don't feel strong enough without my hat."))
		return 0
	return 1

/// The /datum/antagonist/wizard template, from the antag system (relations proposal wave 4: a lookup, not a stored global).
/proc/antag_wizards() as /datum/antagonist/wizard
	return SSantag?.all_antag_types[MODE_WIZARD]
