/datum/vore_look/proc/get_preference_data(mob/owner) as /list /*returns: list(text = json)*/
	return list(
		"digestable" = (pref_setting(owner, PREF_DIGEST) == PREF_YES),
		"devourable" = (pref_setting(owner, PREF_DEVOUR) == PREF_YES),
		"resizable" = (pref_setting(owner, PREF_RESIZE) == PREF_YES),
		"feeding" = (pref_setting(owner, PREF_FEED) == PREF_YES),
		"absorbable" = (pref_setting(owner, PREF_ABSORB) == PREF_YES),
		"digest_leave_remains" = owner.vore_prefs.digest_leave_remains,
		"allowmobvore" = (pref_setting(owner, PREF_MOB_VORE) == PREF_YES),
		"allowtemp" = (pref_setting(owner, PREF_BELLY_TEMP) == PREF_YES),
		"permit_healbelly" = (pref_setting(owner, PREF_HEAL) == PREF_YES),
		"show_vore_fx" = owner.vore_prefs.show_vore_fx,
		"can_be_drop_prey" = (pref_setting(owner, PREF_SPONT_PREY) == PREF_YES),
		"can_be_drop_pred" = (pref_setting(owner, PREF_SPONT_PRED) == PREF_YES),
		"can_be_afk_prey" = (pref_setting(owner, PREF_AFK_PREY) == PREF_YES),
		"can_be_afk_pred" = (pref_setting(owner, PREF_AFK_PRED) == PREF_YES),
		"latejoin_vore" = (pref_setting(owner, PREF_LATEJOIN_PRED) == PREF_YES),
		"latejoin_prey" = (pref_setting(owner, PREF_LATEJOIN_PREY) == PREF_YES),
		"no_spawnpred_warning" = owner.vore_prefs.no_latejoin_vore_warning,
		"no_spawnprey_warning" = owner.vore_prefs.no_latejoin_prey_warning,
		"no_spawnpred_warning_time" = owner.vore_prefs.no_latejoin_vore_warning_time,
		"no_spawnprey_warning_time" = owner.vore_prefs.no_latejoin_prey_warning_time,
		"no_spawnpred_warning_save" = owner.vore_prefs.no_latejoin_vore_warning_persists,
		"no_spawnprey_warning_save" = owner.vore_prefs.no_latejoin_prey_warning_persists,
		"allow_spontaneous_tf" = (pref_setting(owner, PREF_TRANSFORM) == PREF_YES),
		"step_mechanics_active" = (pref_setting(owner, PREF_STEP) == PREF_YES),
		"pickup_mechanics_active" = (pref_setting(owner, PREF_PICKUP) == PREF_YES),
		"strip_mechanics_active" = (pref_setting(owner, PREF_STRIP) == PREF_YES),
		"contaminate_worn_items" = (pref_setting(owner, PREF_AFFECT_WORN) == PREF_YES),
		"noisy" = owner.vore_prefs.noisy,
		//liquid belly prefs
		"liq_rec" = (pref_setting(owner, PREF_REAGENTS_RECEIVE) == PREF_YES),
		"liq_giv" = (pref_setting(owner, PREF_REAGENTS_GIVE) == PREF_YES),
		"liq_apply" = (pref_setting(owner, PREF_REAGENTS_APPLY) == PREF_YES),
		"autotransferable" = STATE_PEEK(owner, movable_misc, autotransferable),
		"noisy_full" = owner.vore_prefs.noisy_full, //Belching while full

		"allow_mind_transfer" = (pref_setting(owner, PREF_MIND_TRANSFER) == PREF_YES),
		"drop_vore" = (pref_setting(owner, PREF_DROP_VORE) == PREF_YES),
		"slip_vore" = (pref_setting(owner, PREF_SLIP_VORE) == PREF_YES),
		"stumble_vore" = (pref_setting(owner, PREF_STUMBLE_VORE) == PREF_YES),
		"throw_vore" = (pref_setting(owner, PREF_THROW_VORE) == PREF_YES),
		"phase_vore" = (pref_setting(owner, PREF_PHASE_VORE) == PREF_YES),
		"food_vore" = (pref_setting(owner, PREF_FOOD_VORE) == PREF_YES),
		"spont_belly_rear" = STATE_GET(owner, spont_belly, spont_belly_rear),
		"spont_belly_left" = STATE_GET(owner, spont_belly, spont_belly_left),
		"spont_belly_front" = STATE_GET(owner, spont_belly, spont_belly_front),
		"spont_belly_right" = STATE_GET(owner, spont_belly, spont_belly_right),
		"consume_liquid_belly" = (pref_setting(owner, PREF_CONSUME_LIQUID) == PREF_YES),
		"digest_pain" = owner.vore_prefs.digest_pain,
		"eating_privacy_global" = owner.vore_prefs.eating_privacy_global,
		"vore_death_privacy" = owner.vore_prefs.vore_death_privacy,
		"allow_mimicry" = (pref_setting(owner, PREF_MIMICRY) == PREF_YES),
		"capture_crystal" = (pref_setting(owner, PREF_CAPTURE_CRYSTAL) == PREF_YES),
		"borg_petting" = (pref_setting(owner, PREF_BORG_PETTING) == PREF_YES),
		//Soulcatcher
		"soulcatcher_allow_capture" = (pref_setting(owner, PREF_SOUL_CAPTURE) == PREF_YES),
		"soulcatcher_allow_transfer" = (pref_setting(owner, PREF_SOUL_TRANSFER) == PREF_YES),
		"soulcatcher_allow_takeover" = (pref_setting(owner, PREF_SOUL_TAKEOVER) == PREF_YES),
		"soulcatcher_allow_deletion" = ((pref_setting(owner, PREF_SOUL_DELETE) == PREF_YES) + (pref_setting(owner, PREF_SOUL_DELETE_INSTANT) == PREF_YES)),
		"max_voreoverlay_alpha" = owner.vore_prefs.max_voreoverlay_alpha,
		"dropdown_preferences" = list(
			"strip_active" = owner.vore_prefs.size_strip_preference,
			"selective_active" = owner.vore_prefs.selective_preference, //Reveal active selective mode in prefs
		)
	)

#define SET_NUTRITION_EX "Set Nutrition Examine"
#define SET_WEIGHT_EX "Set Weight Examine"

/datum/vore_look/proc/get_general_data(mob/owner) as /list /*returns: list(text = list(text = list(text)|num|text)|list(text = null|text)|list(text = num)|list(text)|text)*/
	return list(
		"active_belly" = vore_selected_of(owner)?.name,
		"belly_rub_target" = owner.vore_prefs.belly_rub_target,
		// start, vore sprites
		"aestethic_messages" = compile_aesthetic_messages(owner),
		"vore_sprite_color" = owner.vore_prefs.vore_sprite_color,
		"vore_sprite_multiply" = owner.vore_prefs.vore_sprite_multiply,
		"vore_icon_options" = living_rules_of(owner).vore_icon_bellies,
	)

/datum/vore_look/proc/compile_aesthetic_messages(mob/owner) as /list /*returns: list(text = list(text)|num|text)*/
	if(!aset_message_subtab)
		set_aset_message_subtab(SET_NUTRITION_EX)
	var/list/tab_data /*: list(text = list(text)|num|text) */ = list(
		"possible_messages" = list(SET_NUTRITION_EX, SET_WEIGHT_EX),
		"aest_subtab" = aset_message_subtab
		)
	switch(aset_message_subtab)
		if(SET_NUTRITION_EX)
			tab_data["max_length"] = BELLIES_EXAMINE_MAX
			tab_data["active_message"] = owner.vore_prefs.nutrition_messages
			tab_data["set_action"] = "set_attribute"
			tab_data["sub_action"] = GENERAL_EXAMINE_NUTRI
			tab_data["tooltip"] = "Change the nutrition display messages on examine."
			tab_data["button_label"] = "Display Nutrition Examine"
			tab_data["button_action"] = "toggle_nutrition_ex"
			tab_data["button_data"] = owner.vore_prefs.nutrition_message_visible
			tab_data["button_tooltip"] = "the nutition messages on examine." // those will automatically be preceeded by Enables / Disables!
		if(SET_WEIGHT_EX)
			tab_data["max_length"] = BELLIES_EXAMINE_MAX
			tab_data["active_message"] = owner.vore_prefs.weight_messages
			tab_data["set_action"] = "set_attribute"
			tab_data["sub_action"] = GENERAL_EXAMINE_WEIGHT
			tab_data["tooltip"] = "Change the weight display messages on examine."
			tab_data["button_label"] = "Display Weight Examine"
			tab_data["button_action"] = "toggle_weight_ex"
			tab_data["button_data"] = owner.vore_prefs.weight_message_visible
			tab_data["button_tooltip"] = "the weight messages on examine." // those will automatically be preceeded by Enables / Disables!
	return tab_data

#undef SET_NUTRITION_EX
#undef SET_WEIGHT_EX
