// The Bellies tab of character setup: the open slot's bellies, edited in the tab itself with the Vore Panel's own components, data and
// handlers. The tab shows the data of the creator's setup-mode Vore Panel (code/content/client/preferences/belly_setup.dm: its belly setup
// body, made when this data is first asked for) and sends the panel's own actions, which run the panel's ops with the creator's window as the
// window they were pressed in: the panel's questions (delete a belly, reset its messages, the size multipliers) are asked for that window.
// Each edit is saved to the slot as it is made; this tab stores nothing of its own.

/datum/preference_editor/vore_bellies
	key = "vore_bellies"
	data_reads_outside_prefs = TRUE // the body's vore state and the belly setup body, not only the settings
	category = "bellies"
	sort_order = 10

/// The wire shape of /datum/preference_editor/vore_bellies's build_ui_data(): the slot, whether the player has a body in the round, and the
/// setup-mode Vore Panel's window data (/datum/vore_look's ui_shape(); null without a vore save to load the slot's bellies from).
UI_SCHEMA(pref_editor_vore_bellies, row(slot = int(), in_round = bool(), panel = nullable(row())))
/// ...and of its build_ui_static_data(): the Vore Panel's static window data (the %word lists, the belly name limits).
UI_SCHEMA(pref_editor_vore_bellies_static, row(vore_words = map_of(schema_text(), list_of(schema_text())), min_belly_name = int(), max_belly_name = int()))

/datum/preference_editor/vore_bellies/build_ui_data(datum/preferences/preferences)
	var/mob/viewer = preferences.client()?.mob
	var/list/panel_data
	if(preferences.belly_setup_ensure())
		var/datum/vore_look/panel = preferences.belly_setup_panel()
		panel_data = panel.tgui_data(viewer || panel.host())
	return list(
		"slot" = preferences.default_slot,
		"in_round" = !!(viewer && !isnewplayer(viewer)),
		"panel" = panel_data,
	)

/datum/preference_editor/vore_bellies/build_ui_static_data(datum/preferences/preferences)
	return vore_panel_static_data() // what the Vore Panel's window gets when it opens, shared by every player

/// The tab's actions are the Vore Panel's own (its ui_act() names): only the creator's player may send them.
/datum/preference_editor/vore_bellies/handle_action(datum/preferences/preferences, action as text, list/params /*: list(text = json) */, mob/user, datum/tgui/window)
	if(!user?.client || user.client != preferences.client())
		return PREF_UPDATE_REJECTED
	// A belly's spontaneous-vore sides are a character setting: the creator's own setter (the Preferences tab's), on the player's mob.
	if(action == "set_spont_belly")
		var/datum/preference_editor/vore_prefs/settings = GLOB.preference_editors_by_key["vore_prefs"]
		return settings.apply_action(user, action, params)
	before_action(preferences, user, action)
	return pass_to_panel(preferences, action, params, user, window)

/// Runs the setup-mode panel's op for `action` as `user`, pressed in `window` (the creator's), with the same requirements and setup-mode
/// refusals the panel's own window had. Accepted when the op committed or waits on a question (asked for `window`), rejected when refused.
/datum/preference_editor/vore_bellies/proc/pass_to_panel(datum/preferences/preferences, action as text, list/params /*: list(text = json) */, mob/user, datum/tgui/window) as num
	if(!preferences.belly_setup_ensure())
		return PREF_UPDATE_REJECTED
	var/datum/vore_look/panel = preferences.belly_setup_panel()
	var/datum/op_result/result = present_ui_act(panel, user, action, islist(params) ? params : list(), window)
	if(!result)
		log_vore("[key_name(user)] sent the Bellies tab an action the Vore Panel has no op for: [action]")
		return PREF_UPDATE_REJECTED
	if(result.outcome == ACT_REFUSED)
		log_vore("[key_name(user)]: Bellies tab action [action] refused ([reason_text(result.reason)])")
		return PREF_UPDATE_REJECTED
	return PREF_UPDATE_ACCEPTED
