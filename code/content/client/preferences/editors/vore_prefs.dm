// The Preferences tab of character setup: the vore preferences (what may be done to you, spontaneous vore, soulcatcher, spawn and FX
// settings). They are stored in the vore save (client.prefs_vr) and live on the player's mob (mob.vore_prefs), as they always were; this
// editor neither stores nor changes them itself. A button sends the action the Vore Panel's own button used to send, and the
// Vore Panel's handler for it (/datum/vore_look/proc/ui_act_*, run through op_ui_act()) changes the live mob and the vore save's copy.
// The mob's settings are then written to the vore save, so a change persists as it happens, like the rest of the character setup.
// The tab also holds the adult content settings (the player's own preferences, not the character's), changed through "toggle_adult".

/// The adult content settings the Preferences tab holds: wire name -> the player preference.
GLOBAL_LIST_INIT(adult_content_prefs, list(
	"visible_tummies" = /datum/preference/toggle/tummy_sprites,
	"micro_pickup" = /datum/preference/toggle/micro_pickup,
))

/// The Vore Panel actions that change a preference: the ones this tab may send on.
GLOBAL_LIST_INIT(vore_pref_actions, list(
	"toggle_digest", "toggle_absorbable", "toggle_devour", "toggle_mobvore", "toggle_allowtemp", "toggle_feed", "toggle_healbelly",
	"toggle_dropnom_prey", "toggle_dropnom_pred", "toggle_afk_prey", "toggle_afk_pred",
	"toggle_drop_vore", "toggle_slip_vore", "toggle_stumble_vore", "toggle_throw_vore", "toggle_phase_vore", "toggle_food_vore",
	"toggle_digest_pain", "toggle_consume_liquid_belly", "toggle_latejoin_vore", "toggle_latejoin_prey",
	"toggle_no_latejoin_vore_warning", "toggle_no_latejoin_prey_warning",
	"toggle_no_latejoin_vore_warning_persists", "toggle_no_latejoin_prey_warning_persists",
	"adjust_no_latejoin_vore_warning_time", "adjust_no_latejoin_prey_warning_time",
	"toggle_noisy", "toggle_noisy_full", "toggle_resize", "toggle_steppref", "toggle_pickuppref", "toggle_strippref",
	"toggle_contaminate_pref", "toggle_leaveremains", "toggle_allow_spontaneous_tf", "toggle_allow_mind_transfer",
	"toggle_global_privacy", "toggle_death_privacy", "toggle_mimicry", "toggle_autotransferable", "toggle_capture_crystal", "toggle_borg_petting",
	"toggle_liq_rec", "toggle_liq_giv", "toggle_liq_apply", "toggle_fx", "set_max_voreoverlay_alpha", "set_spont_belly",
	"switch_selective_mode_pref", "switch_strip_mode_pref",
	"toggle_soulcatcher_allow_capture", "toggle_soulcatcher_allow_transfer", "toggle_soulcatcher_allow_takeover", "toggle_soulcatcher_allow_deletion",
))

/datum/preference_editor/vore_prefs
	key = "vore_prefs"
	data_reads_outside_prefs = TRUE // the body's vore state and the belly setup body, not only the settings
	category = "preferences"
	sort_order = 10

/// The wire shape of /datum/preference_editor/vore_prefs's build_ui_data(): the Vore Panel's preference data (/datum/vore_look/proc/get_preference_data())
/// and the spontaneous-vore choices (the bellies listed are the open slot's, read from its vore save), null while the player has no body to read the
/// settings from; and the adult content settings.
UI_SCHEMA(pref_editor_vore_prefs, row(adult = row(visible_tummies = bool(), micro_pickup = bool()), prefs = nullable(row()), spont = nullable(row(active_belly = nullable(schema_text()), bellies = list_of(row()), spont_rear = nullable(schema_text()), spont_front = nullable(schema_text()), spont_left = nullable(schema_text()), spont_right = nullable(schema_text())))))

/datum/preference_editor/vore_prefs/build_ui_data(datum/preferences/preferences)
	var/list/adult = list()
	for(var/wire_name in GLOB.adult_content_prefs)
		adult[wire_name] = preferences.read_preference(GLOB.adult_content_prefs[wire_name]) ? TRUE : FALSE
	var/mob/M = preferences.client()?.mob
	if(!M)
		return list("adult" = adult, "prefs" = null, "spont" = null)
	var/datum/vore_look/panel = M.vore_panel_ensure()
	// The choices are the slot's bellies (the vore save the creator edits), not the bellies of the mob the player has now: a lobby mob has
	// none, and a body in the round may hold others. The current belly of a body loaded from the slot is its first.
	var/list/slot_bellies = preferences.belly_setup_store()?.saved_belly_rows() || list()
	var/list/first_belly = length(slot_bellies) ? slot_bellies[1] : null
	return list(
		"adult" = adult,
		"prefs" = panel.get_preference_data(M),
		"spont" = list(
			"active_belly" = first_belly?["name"],
			"bellies" = slot_bellies,
			"spont_rear" = STATE_GET(M, spont_belly, spont_belly_rear),
			"spont_front" = STATE_GET(M, spont_belly, spont_belly_front),
			"spont_left" = STATE_GET(M, spont_belly, spont_belly_left),
			"spont_right" = STATE_GET(M, spont_belly, spont_belly_right),
		),
	)

/// /datum/preference_editor/vore_prefs's actions: the Vore Panel's preference actions (GLOB.vore_pref_actions), arguments through the handlers' own schemas.
/datum/preference_editor/vore_prefs/handle_action(datum/preferences/preferences, action, list/params, mob/user)
	if(action == "toggle_adult")
		var/list/typed = payload_args(src, params, list("pref" = enum(assoc_to_keys(GLOB.adult_content_prefs))))
		if(!typed)
			return PREF_UPDATE_REJECTED
		before_action(preferences, user, action)
		var/pref_type = GLOB.adult_content_prefs[typed["pref"]]
		preferences.update_preference_by_type(pref_type, !preferences.read_preference(pref_type))
		log_input("Preferences: [key_name(user)] toggled the adult content setting [typed["pref"]].")
		return PREF_UPDATE_ACCEPTED
	if(!(action in GLOB.vore_pref_actions))
		return ..()
	if(!user?.client || user.client != preferences.client())
		return PREF_UPDATE_REJECTED
	return apply_action(user, action, params)

/// Runs one preference action on the user's own Vore Panel (its handler changes the live mob and the vore save's copy), then writes the
/// mob's vore settings to the vore save.
/datum/preference_editor/vore_prefs/proc/apply_action(mob/user, action, list/params)
	var/datum/vore_look/panel = user.vore_panel_ensure()
	var/was_unsaved = panel.unsaved_changes // the bellies may hold edits this change says nothing about
	var/datum/op_result/result = op_ui_act(user, panel, action, params || list())
	if(!result || !(result.outcome & ACT_COMMITTED))
		return PREF_UPDATE_REJECTED
	if(user.save_vore_settings())
		panel.set_unsaved_changes(was_unsaved)
	else if(user.client)
		to_chat(user, span_warning("This body is not your character, so the change applies to it only. Save it from the Vore Panel to keep it."))
	log_vore("[key_name(user)] set [action] in character setup")
	return PREF_UPDATE_ACCEPTED
