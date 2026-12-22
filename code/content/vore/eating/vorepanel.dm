//
// Vore management panel for players
//

#define STATION_PREF_NAME "Fluff"
#define VORE_BELLY_TAB 0
#define VORE_INSIDE_TAB 1
#define SOULCATCHER_TAB 2
#define GENERAL_TAB 3
/// The selected belly's Contents sub-tab (tabToNames in the window).
#define VORE_CONTENTS_SUBTAB 6

/// The mob's vore panel (LK_VORE_PANEL, gone with the mob), or null.
/mob/proc/vore_panel() as /datum/vore_look
	return link_get(src, LK_VORE_PANEL)

/// The mob's vore panel, made when it has none (a non-living mob starts its vore first). The Vore Panel verb and the vore tab of
/// character setup act through it: its handlers are the one place a vore preference is changed.
/mob/proc/vore_panel_ensure() as /datum/vore_look
	if(!isliving(src))
		init_vore(TRUE)

	var/datum/vore_look/panel = vore_panel()
	if(!panel)
		if(!isnewplayer(src))
			log_vore("[src] ([type], [REF(src)]) didn't have a vorePanel and tried to use the verb.")
		panel = new /datum/vore_look(src)
		link_make(src, LK_VORE_PANEL, panel)
	return panel

/mob/proc/insidePanel() as null
	set name = "Vore Panel"
	set hidden = TRUE // the HUD's vore panel button opens it

	if(ticker_current_state() == GAME_STATE_STARTUP)
		return

	vore_panel_ensure().tgui_interact(src)

/mob/proc/updateVRPanel() as null //Panel popup update call from belly events.
	var/datum/vore_look/panel = vore_panel()
	if(panel)
		SStgui.update_uis(panel)

//
// Callback Handler for the Inside form
//
/datum/vore_look
	var/tmp/mob/host	// Note, we do this in case we ever want to allow people to view others vore panels
	var/unsaved_changes = FALSE as num
	var/show_pictures = TRUE as num
	var/icon_overflow = FALSE as num
	var/max_icon_content = 21 as num //Contents above this disable icon mode. 21 for nice 3 rows to fill the default panel window.
	var/active_tab = 0 as num // our current tab
	var/active_vore_tab = 0 as num // our vore sub tab
	var/message_option = 0 as num // our examine subtab
	var/message_subtab as text|null // our examine subtab
	var/sc_message_subtab as text|null // our soulcatcher message subtab
	var/aset_message_subtab as text|null
	var/selected_message as text|null
	var/preset_colors = null as text
	/// Setup mode: the character creator's preferences whose belly setup body `host` is (/datum/preferences/proc/belly_setup_ensure()).
	/// Null for every other panel. The one switch of setup mode: the viewer is the creator's player, not the host; the panel has no window
	/// of its own (the creator's Bellies tab shows its data and sends its actions), shows the bellies and the soulcatcher settings, refuses
	/// what needs a body in the round or is a character setting (setup_*_refusal()), and each edit is saved to the slot by the creator
	/// (belly_setup_edited()), so its Save and Reload are refused.
	var/tmp/datum/preferences/setup_for

/datum/vore_look/New(mob/new_host)
	if(istype(new_host))
		rel_set(src, nameof(host), new_host)
	. = ..()

/datum/vore_look/tgui_close(mob/user)
	if(user)
		user.write_preference_directly(/datum/preference/text/preset_colors, preset_colors)
	. = ..()

CAPABILITIES(/datum/vore_look)
	interface("VorePanel", title = "Vore Panel", state = nameof(GLOB.tgui_vorepanel_state))
	ui_shape(vore_words = map_of(schema_text(), list_of(schema_text())), min_belly_name = int(), max_belly_name = int(), unsaved_changes = bool(), setup = bool(), active_tab = int(), presets = schema_text(), persist_edit_mode = bool(), inside = nullable(row()), host_mobtype = nullable(row(is_cyborg = bool(), is_vore_simple_mob = bool())), show_pictures = nullable(bool()), icon_overflow = nullable(bool()), prey_abilities = nullable(list_of(row())), intent_data = nullable(row()), our_bellies = nullable(list_of(row())), selected = nullable(row()), soulcatcher = nullable(row()), abilities = nullable(row()), general_pref_data = nullable(row()), active_vore_tab = nullable(int()))
	op("set_attribute", ui_act("set_attribute", arg("attribute", schema_text(4096)), arg("val"), arg("msgtype")), needs(req(PROC_REF(setup_attribute_refusal))), then(PROC_REF(ui_act_set_attribute)))
	op("liq_set_attribute", ui_act("liq_set_attribute", arg("attribute", schema_text(4096)), arg("val"), arg("msgtype")), then(PROC_REF(ui_act_liq_set_attribute)))
	op("change_tab", ui_act("change_tab", arg("tab", num())), needs(req(PROC_REF(setup_tab_refusal))), then(PROC_REF(ui_act_change_tab)))
	op("change_vore_tab", ui_act("change_vore_tab", arg("tab", num())), needs(req(PROC_REF(setup_vore_tab_refusal))), then(PROC_REF(ui_act_change_vore_tab)))
	op("change_message_option", ui_act("change_message_option", arg("tab", num())), then(PROC_REF(ui_act_change_message_option)))
	op("change_message_type", ui_act("change_message_type", arg("tab", schema_text(4096))), then(PROC_REF(ui_act_change_message_type)))
	op("set_current_message", ui_act("set_current_message", arg("tab", schema_text(4096))), then(PROC_REF(ui_act_set_current_message)))
	op("change_sc_message_option", ui_act("change_sc_message_option", arg("tab", schema_text(4096))), then(PROC_REF(ui_act_change_sc_message_option)))
	op("change_aset_message_option", ui_act("change_aset_message_option", arg("tab", schema_text(4096))), then(PROC_REF(ui_act_change_aset_message_option)))
	op("show_pictures", ui_act("show_pictures"), then(PROC_REF(ui_act_show_pictures)))
	op("toggle_editmode_persistence", ui_act("toggle_editmode_persistence"), then(PROC_REF(ui_act_toggle_editmode_persistence)))
	op("newbelly", ui_act("newbelly", arg("val", schema_text(4096))), then(PROC_REF(ui_act_newbelly)))
	op("importpanel", ui_act("importpanel"), then(PROC_REF(ui_act_importpanel)))
	op("bellypick", ui_act("bellypick", arg("bellypick", schema_ref())), then(PROC_REF(ui_act_bellypick)))
	op("move_belly", ui_act("move_belly", arg("dir", num())), then(PROC_REF(ui_act_move_belly)))
	op("saveprefs", ui_act("saveprefs"), needs(req(PROC_REF(setup_autosave_refusal))), then(PROC_REF(ui_act_saveprefs)))
	op("check_belly_liquid", ui_act("check_belly_liquid"), needs(req(PROC_REF(setup_world_refusal))), then(PROC_REF(ui_act_check_belly_liquid)))
	op("transfer_liquid", ui_act("transfer_liquid"), needs(req(PROC_REF(setup_world_refusal))), then(PROC_REF(ui_act_transfer_liquid)))
	op("fix_vore_effects", ui_act("fix_vore_effects"), needs(req(PROC_REF(setup_world_refusal))), then(PROC_REF(ui_act_fix_vore_effects)))
	op("print_belly_settings", ui_act("print_belly_settings"), needs(req(PROC_REF(setup_world_refusal))), then(PROC_REF(ui_act_print_belly_settings)))
	op("reloadprefs", ui_act("reloadprefs"), needs(req(PROC_REF(setup_autosave_refusal))), asks(/datum/prompt/choice/vore_reload_preferences, fields = list("question" = "Are you sure you want to reload character slot preferences? This will remove your current vore organs and eject their contents.", "title" = "Confirmation", "choices" = list("Reload", "Cancel"), "buttons" = TRUE), step = "reload"), then(PROC_REF(ui_act_reloadprefs)))
	op("loadprefsfromslot", ui_act("loadprefsfromslot"), needs(req(PROC_REF(setup_world_refusal))), asks(/datum/prompt/choice/vore_load_preferences, fields = list("question" = "Are you sure you want to load another character slot's preferences? This will remove your current vore organs and eject their contents. This will not be immediately saved to your character slot, and you will need to save manually to overwrite your current bellies and preferences.", "title" = "Confirmation", "choices" = list("Load", "Cancel"), "buttons" = TRUE), step = "load"), then(PROC_REF(ui_act_loadprefsfromslot)))
	op("exportpanel", ui_act("exportpanel"), then(PROC_REF(ui_act_exportpanel)))
	op("toggle_dropnom_pred", ui_act("toggle_dropnom_pred"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_dropnom_pred)))
	op("toggle_dropnom_prey", ui_act("toggle_dropnom_prey"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_dropnom_prey)))
	op("toggle_afk_pred", ui_act("toggle_afk_pred"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_afk_pred)))
	op("toggle_afk_prey", ui_act("toggle_afk_prey"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_afk_prey)))
	op("toggle_latejoin_vore", ui_act("toggle_latejoin_vore"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_latejoin_vore)))
	op("toggle_latejoin_prey", ui_act("toggle_latejoin_prey"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_latejoin_prey)))
	op("toggle_allow_spontaneous_tf", ui_act("toggle_allow_spontaneous_tf"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_allow_spontaneous_tf)))
	op("toggle_digest", ui_act("toggle_digest"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_digest)))
	op("toggle_allowtemp", ui_act("toggle_allowtemp"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_allowtemp)))
	op("toggle_global_privacy", ui_act("toggle_global_privacy"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_global_privacy)))
	op("toggle_death_privacy", ui_act("toggle_death_privacy"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_death_privacy)))
	op("toggle_mimicry", ui_act("toggle_mimicry"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_mimicry)))
	op("toggle_capture_crystal", ui_act("toggle_capture_crystal"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_capture_crystal)))
	op("toggle_borg_petting", ui_act("toggle_borg_petting"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_borg_petting)))
	op("toggle_devour", ui_act("toggle_devour"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_devour)))
	op("toggle_resize", ui_act("toggle_resize"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_resize)))
	op("toggle_feed", ui_act("toggle_feed"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_feed)))
	op("toggle_absorbable", ui_act("toggle_absorbable"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_absorbable)))
	op("toggle_leaveremains", ui_act("toggle_leaveremains"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_leaveremains)))
	op("toggle_mobvore", ui_act("toggle_mobvore"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_mobvore)))
	op("toggle_steppref", ui_act("toggle_steppref"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_steppref)))
	op("toggle_pickuppref", ui_act("toggle_pickuppref"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_pickuppref)))
	op("toggle_strippref", ui_act("toggle_strippref"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_strippref)))
	op("toggle_contaminate_pref", ui_act("toggle_contaminate_pref"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_contaminate_pref)))
	op("toggle_allow_mind_transfer", ui_act("toggle_allow_mind_transfer"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_allow_mind_transfer)))
	op("toggle_healbelly", ui_act("toggle_healbelly"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_healbelly)))
	op("toggle_fx", ui_act("toggle_fx"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_fx)))
	op("toggle_noisy", ui_act("toggle_noisy"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_noisy)))
	op("set_max_voreoverlay_alpha", ui_act("set_max_voreoverlay_alpha", arg("val", num())), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_set_max_voreoverlay_alpha)))
	op("toggle_liq_rec", ui_act("toggle_liq_rec"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_liq_rec)))
	op("toggle_liq_giv", ui_act("toggle_liq_giv"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_liq_giv)))
	op("toggle_liq_apply", ui_act("toggle_liq_apply"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_liq_apply)))
	op("toggle_autotransferable", ui_act("toggle_autotransferable"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_autotransferable)))
	op("toggle_noisy_full", ui_act("toggle_noisy_full"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_noisy_full)))
	op("toggle_drop_vore", ui_act("toggle_drop_vore"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_drop_vore)))
	op("toggle_slip_vore", ui_act("toggle_slip_vore"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_slip_vore)))
	op("toggle_stumble_vore", ui_act("toggle_stumble_vore"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_stumble_vore)))
	op("toggle_throw_vore", ui_act("toggle_throw_vore"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_throw_vore)))
	op("toggle_phase_vore", ui_act("toggle_phase_vore"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_phase_vore)))
	op("toggle_food_vore", ui_act("toggle_food_vore"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_food_vore)))
	op("toggle_consume_liquid_belly", ui_act("toggle_consume_liquid_belly"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_consume_liquid_belly)))
	op("toggle_digest_pain", ui_act("toggle_digest_pain"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_digest_pain)))
	op("switch_selective_mode_pref", ui_act("switch_selective_mode_pref", arg("val")), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_switch_selective_mode_pref)))
	op("switch_strip_mode_pref", ui_act("switch_strip_mode_pref", arg("val", num())), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_switch_strip_mode_pref)))
	op("toggle_nutrition_ex", ui_act("toggle_nutrition_ex"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_nutrition_ex)))
	op("toggle_weight_ex", ui_act("toggle_weight_ex"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_weight_ex)))
	op("set_vs_color", ui_act("set_vs_color", arg("attribute", schema_text(4096)), arg("val", schema_text(4096))), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_set_vs_color)))
	op("toggle_vs_multiply", ui_act("toggle_vs_multiply", arg("attribute", schema_text(4096))), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_vs_multiply)))
	op("set_belly_rub", ui_act("set_belly_rub", arg("val", schema_text(4096))), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_set_belly_rub)))
	op("toggle_no_latejoin_vore_warning", ui_act("toggle_no_latejoin_vore_warning"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_no_latejoin_vore_warning)))
	op("toggle_no_latejoin_prey_warning", ui_act("toggle_no_latejoin_prey_warning"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_no_latejoin_prey_warning)))
	op("adjust_no_latejoin_vore_warning_time", ui_act("adjust_no_latejoin_vore_warning_time", arg("new_pred_time", num())), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_adjust_no_latejoin_vore_warning_time)))
	op("adjust_no_latejoin_prey_warning_time", ui_act("adjust_no_latejoin_prey_warning_time", arg("new_prey_time", num())), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_adjust_no_latejoin_prey_warning_time)))
	op("toggle_no_latejoin_vore_warning_persists", ui_act("toggle_no_latejoin_vore_warning_persists"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_no_latejoin_vore_warning_persists)))
	op("toggle_no_latejoin_prey_warning_persists", ui_act("toggle_no_latejoin_prey_warning_persists"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_no_latejoin_prey_warning_persists)))
	op("toggle_soulcatcher_allow_capture", ui_act("toggle_soulcatcher_allow_capture"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_soulcatcher_allow_capture)))
	op("toggle_soulcatcher_allow_transfer", ui_act("toggle_soulcatcher_allow_transfer"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_soulcatcher_allow_transfer)))
	op("toggle_soulcatcher_allow_takeover", ui_act("toggle_soulcatcher_allow_takeover"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_soulcatcher_allow_takeover)))
	op("toggle_soulcatcher_allow_deletion", ui_act("toggle_soulcatcher_allow_deletion"), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(ui_act_toggle_soulcatcher_allow_deletion)))
	op("adjust_own_size", ui_act("adjust_own_size", arg("new_mob_size", num())), needs(req(PROC_REF(setup_world_refusal))), then(PROC_REF(ui_act_adjust_own_size)))
	op("soulcatcher_release_all", ui_act("soulcatcher_release_all"), needs(req(PROC_REF(setup_world_refusal))), then(PROC_REF(ui_act_soulcatcher_release_all)))
	op("soulcatcher_erase_all", ui_act("soulcatcher_erase_all"), needs(req(PROC_REF(setup_world_refusal))), then(PROC_REF(ui_act_soulcatcher_erase_all)))
	op("soulcatcher_release", ui_act("soulcatcher_release"), needs(req(PROC_REF(setup_world_refusal))), then(PROC_REF(ui_act_soulcatcher_release)))
	op("soulcatcher_transfer", ui_act("soulcatcher_transfer"), needs(req(PROC_REF(setup_world_refusal))), then(PROC_REF(ui_act_soulcatcher_transfer)))
	op("soulcatcher_delete", ui_act("soulcatcher_delete"), needs(req(PROC_REF(setup_world_refusal))), then(PROC_REF(ui_act_soulcatcher_delete)))
	op("soulcatcher_transfer_control", ui_act("soulcatcher_transfer_control"), needs(req(PROC_REF(setup_world_refusal))), then(PROC_REF(ui_act_soulcatcher_transfer_control)))
	op("soulcatcher_release_control", ui_act("soulcatcher_release_control"), needs(req(PROC_REF(setup_world_refusal))), then(PROC_REF(ui_act_soulcatcher_release_control)))
	op("soulcatcher_select", ui_act("soulcatcher_select", arg("selected_soul", schema_ref())), needs(req(PROC_REF(setup_world_refusal))), then(PROC_REF(ui_act_soulcatcher_select)))
	op("soulcatcher_toggle", ui_act("soulcatcher_toggle"), then(PROC_REF(ui_act_soulcatcher_toggle)))
	op("soulcatcher_sfx", ui_act("soulcatcher_sfx", arg("val", schema_ref(/obj))), then(PROC_REF(ui_act_soulcatcher_sfx)))
	op("toggle_self_catching", ui_act("toggle_self_catching"), then(PROC_REF(ui_act_toggle_self_catching)))
	op("toggle_prey_catching", ui_act("toggle_prey_catching"), then(PROC_REF(ui_act_toggle_prey_catching)))
	op("toggle_drain_catching", ui_act("toggle_drain_catching"), then(PROC_REF(ui_act_toggle_drain_catching)))
	op("toggle_ghost_catching", ui_act("toggle_ghost_catching"), then(PROC_REF(ui_act_toggle_ghost_catching)))
	op("toggle_ext_hearing", ui_act("toggle_ext_hearing"), then(PROC_REF(ui_act_toggle_ext_hearing)))
	op("toggle_ext_vision", ui_act("toggle_ext_vision"), then(PROC_REF(ui_act_toggle_ext_vision)))
	op("toggle_mind_backup", ui_act("toggle_mind_backup"), then(PROC_REF(ui_act_toggle_mind_backup)))
	op("toggle_sr_projecting", ui_act("toggle_sr_projecting"), then(PROC_REF(ui_act_toggle_sr_projecting)))
	op("toggle_vore_sfx", ui_act("toggle_vore_sfx"), then(PROC_REF(ui_act_toggle_vore_sfx)))
	op("toggle_sr_vision", ui_act("toggle_sr_vision"), then(PROC_REF(ui_act_toggle_sr_vision)))
	op("soulcatcher_rename", ui_act("soulcatcher_rename", arg("val", schema_text(4096))), then(PROC_REF(ui_act_soulcatcher_rename)))
	op(SC_INTERIOR_MESSAGE, ui_act(SC_INTERIOR_MESSAGE, arg("val")), then(PROC_REF(ui_act_sc_interior_message)))
	op(SC_CAPTURE_MEESAGE, ui_act(SC_CAPTURE_MEESAGE, arg("val")), then(PROC_REF(ui_act_sc_capture_meesage)))
	op(SC_TRANSIT_MESSAGE, ui_act(SC_TRANSIT_MESSAGE, arg("val")), then(PROC_REF(ui_act_sc_transit_message)))
	op(SC_RELEASE_MESSAGE, ui_act(SC_RELEASE_MESSAGE, arg("val")), then(PROC_REF(ui_act_sc_release_message)))
	op(SC_TRANSFERE_MESSAGE, ui_act(SC_TRANSFERE_MESSAGE, arg("val")), then(PROC_REF(ui_act_sc_transfere_message)))
	op(SC_DELETE_MESSAGE, ui_act(SC_DELETE_MESSAGE, arg("val")), then(PROC_REF(ui_act_sc_delete_message)))
	op("preset", ui_act("preset", arg("color", schema_text(4096)), arg("index", num())), then(PROC_REF(ui_act_preset)))
	op("pick_from_inside", ui_act("pick_from_inside", arg("pick", schema_ref(/atom/movable)), arg("belly", schema_ref(/obj/belly)), arg("option", schema_text(64))), needs(req(PROC_REF(setup_world_refusal))),
		asks(/datum/prompt/choice, fields = list("question" = "What do you want to do to them?", "title" = "Query", "choices" = list("Examine","Help Out","Devour"), "buttons" = TRUE, "timeout" = 0), step = "a1", when_proc = PROC_REF(asks_inside_mob)),
		asks(/datum/prompt/choice, fields = list("question" = "What do you want to do to that?", "title" = "Query", "choices" = list("Examine","Use Hand"), "buttons" = TRUE, "timeout" = 0), step = "a2", when_proc = PROC_REF(asks_inside_item)),
		then(PROC_REF(ui_act_pick_from_inside)))
	op("pick_from_outside", ui_act("pick_from_outside", arg("pickall", bool(), optional = TRUE), arg("intent", schema_text(64), optional = TRUE), arg("val", schema_ref(/obj/belly)), arg("pick", schema_ref(/atom/movable)), arg("option", schema_text(64), optional = TRUE), arg("targetBelly", schema_ref(/obj/belly))), needs(req(PROC_REF(setup_world_refusal))),
		asks(/datum/prompt/choice, fields = list("question" = computed(PROC_REF(pick_question)), "title" = "Vore Pick", "choices" = computed(PROC_REF(pick_choices)), "timeout" = 0), step = "a1", when_proc = PROC_REF(asks_pick)),
		asks(/datum/prompt/choice, fields = list("question" = computed(PROC_REF(move_question)), "title" = "Select Belly", "choices" = computed(PROC_REF(move_choices)), "timeout" = 0), step = "a2", when_proc = PROC_REF(asks_move)),
		asks(/datum/prompt/choice, fields = list("question" = "Who do you want to receive the target?", "title" = "Select Predator", "choices" = computed(PROC_REF(transfer_candidates_of)), "timeout" = 0), step = "a3", when_proc = PROC_REF(asks_transfer_who)),
		asks(/datum/prompt/choice, fields = list("question" = computed(PROC_REF(move_question)), "title" = "Select Belly", "choices" = computed(PROC_REF(transfer_belly_choices)), "timeout" = 0), step = "a4", when_proc = PROC_REF(asks_transfer_belly)),
		asks(/datum/prompt/choice, fields = list("question" = computed(PROC_REF(transfer_offer_question)), "title" = "Feeding Offer", "choices" = list("Yes", "No"), "buttons" = TRUE, "timeout" = 0), step = "a5", when_proc = PROC_REF(asks_transfer_offer), answerer = PROC_REF(transfer_receiver)),
		asks(/datum/prompt/choice, fields = list("question" = computed(PROC_REF(process_question)), "title" = "Instant Process", "choices" = computed(PROC_REF(process_choices)), "timeout" = 0), step = "a8", when_proc = PROC_REF(asks_process)),
		then(PROC_REF(ui_act_pick_from_outside)))
	op("prey_ability", ui_act("prey_ability", arg("belly", schema_ref(/obj/belly)), arg("ability", schema_text(64))), needs(req(PROC_REF(setup_world_refusal))), then(PROC_REF(perform_prey_ability)))
	op("set_spont_belly", ui_act("set_spont_belly", arg("attribute", schema_text(64)), arg("val", schema_text(MAX_NAME_LEN))), needs(req(PROC_REF(setup_settings_refusal))), then(PROC_REF(set_spont_belly)))
	ref_one(nameof(host))
	ref_one(nameof(setup_for))

// This looks weird, but all tgui_host is used for is state checking
// So this allows us to use the self_state just fine.
/datum/vore_look/tgui_host(mob/user)
	if(setup_for)
		// A setup body is no one's own mob: the creator's player uses its panel (the state then sees the viewer as the host), anyone else
		// sees a host that is not them and is closed out.
		return (user?.client && user.client == setup_for.client()) ? user : setup_for
	return host()

/// Marks the host's bellies as edited since the last save (or saved). Every edit of the panel sets it; in setup mode an edit is written to
/// the slot on the next tick (the creator saves each edit as it is made) and the creator's window is pushed, so its Bellies tab shows it.
/datum/vore_look/proc/set_unsaved_changes(value as num) as num
	if(setup_for)
		if(value)
			setup_for.belly_setup_edited()
		if(length(setup_for.open_tguis))
			setup_for.schedule_data_push()
	if(TRACKED_UNCHANGED(unsaved_changes, value))
		return FALSE
	unsaved_changes = value
	tracked_changed(src, nameof(unsaved_changes))
	return TRUE

SETTER(/datum/vore_look, unsaved_changes)

/// The panel edits a character creator's belly setup body (setup_for), not a body in the round.
/datum/vore_look/proc/is_setup() as num
	return !!setup_for

/// The mob whose spontaneous-vore bellies this panel's belly editor shows and changes: the body in the round, or in setup mode the
/// creator's player's own mob (a character setting, stored and saved with its vore settings, not with the slot's bellies).
/datum/vore_look/proc/spont_holder() as /mob
	return setup_for ? setup_for.client()?.mob : host()

/// Keeps the spontaneous-vore sides that named a belly when it is renamed (`new_name`) or deleted (null). In setup mode the change is a
/// character setting of the player's mob, saved with its vore settings at once; in the round it waits for the panel's save like the rest.
/datum/vore_look/proc/spont_follow_belly(old_name as text, new_name as text) as null
	var/mob/holder = spont_holder()
	if(!holder || !old_name)
		return
	var/changed = vore_spont_rename(holder, old_name, new_name)
	if(!changed)
		return
	log_vore("[key_name(holder)]: [changed] spontaneous-vore side(s) of belly [old_name] [new_name ? "moved to [new_name] (renamed)" : "cleared (deleted)"][is_setup() ? " in character setup" : ""]")
	if(is_setup())
		holder.save_vore_settings()

/// Why an op that needs a body in the round (its contents, its prey, its size, the soulcatcher's captured minds) is refused in setup mode, or null.
/datum/vore_look/proc/setup_world_refusal(datum/act/op/A) as /datum/msg/instance
	return setup_for ? msg_reason("the character creator's belly setup has no body in the round") : null

/// Why a character setting is refused in setup mode, or null: the creator edits it on its Preferences tab (the belly setup saves bellies only).
/datum/vore_look/proc/setup_settings_refusal(datum/act/op/A) as /datum/msg/instance
	return setup_for ? msg_reason("that is a character setting: change it on the Preferences tab of character setup") : null

/// Setup mode saves each edit as it is made (/datum/preferences/proc/belly_setup_edited()): there is nothing to save or reload by hand.
/datum/vore_look/proc/setup_autosave_refusal(datum/act/op/A) as /datum/msg/instance
	return setup_for ? msg_reason("the character creator saves your bellies to the slot as you edit them") : null

/// Setup mode shows the Bellies and Soulcatcher tabs only (Inside needs a body in a belly, General holds the character settings).
/datum/vore_look/proc/setup_tab_refusal(datum/act/op/A) as /datum/msg/instance
	if(!setup_for)
		return null
	var/tab = A.args["tab"]
	return (tab == VORE_BELLY_TAB || tab == SOULCATCHER_TAB) ? null : msg_reason("the character creator's belly setup shows the Bellies and Soulcatcher tabs only")

/// Setup mode hides a belly's Contents tab (a setup body has eaten no one).
/datum/vore_look/proc/setup_vore_tab_refusal(datum/act/op/A) as /datum/msg/instance
	if(!setup_for)
		return null
	return A.args["tab"] == VORE_CONTENTS_SUBTAB ? msg_reason("the character creator's belly setup has no belly contents") : null

/// The belly settings that act on a body in the round (the belly overlay preview) or are character settings (the general examine
/// messages) are refused in setup mode.
/datum/vore_look/proc/setup_attribute_refusal(datum/act/op/A) as /datum/msg/instance
	if(!setup_for)
		return null
	var/attribute = A.args["attribute"]
	if(attribute == "b_preview_belly" || attribute == "b_clear_preview")
		return msg_reason("the character creator's belly setup has no body in the round to preview on")
	if(attribute == "b_msgs" && (A.args["msgtype"] == GENERAL_EXAMINE_NUTRI || A.args["msgtype"] == GENERAL_EXAMINE_WEIGHT))
		return msg_reason("that is a character setting, kept with the vore preferences, not with the bellies")
	return null

// Note, in order to allow others to look at others vore panels, this state would need
// to be modified.

/// Use the shared appearance key, including clothing and the current mob state.
/datum/vore_look/proc/cached_nom_icon(atom/target) as num|text
	return portrait_request(target, SOUTH, src, PROC_REF(content_portrait_ready))?.b64

/datum/vore_look/proc/content_portrait_ready(datum/portrait/P) as null
	SStgui.update_uis(src)

/// The Vore Panel's static window data, the same for every viewer: the %word lists of its text boxes and the belly name limits. The panel's
/// window and the character creator's Bellies tab (/datum/preference_editor/vore_bellies) both send it.
/proc/vore_panel_static_data() as /list /*returns: list(text = list(text = list(text))|num)*/
	return list(
		"vore_words" = list(
			"%goo" = GLOB.vore_words_goo,
			"%happybelly" = GLOB.vore_words_hbellynoises,
			"%fat" = GLOB.vore_words_fat,
			"%grip" = GLOB.vore_words_grip,
			"%cozy" = GLOB.vore_words_cozyholdingwords,
			"%angry" = GLOB.vore_words_angry,
			"%acid" = GLOB.vore_words_acid,
			"%snack" = GLOB.vore_words_snackname,
			"%hot" = GLOB.vore_words_hot,
			"%snake" = GLOB.vore_words_snake,
		),
		"min_belly_name" = BELLIES_NAME_MIN,
		"max_belly_name" = BELLIES_NAME_MAX,
	)

/datum/vore_look/ui_static_data(datum/act/eval/A)
	var/mob/user = A.actor
	var/list/data = ..()
	var/list/shared /*: list(text = list(text = list(text))|num) */ = vore_panel_static_data()
	for(var/key in shared)
		data[key] = shared[key]
	set_preset_colors(text_or_null(user.read_preference(/datum/preference/text/preset_colors)))

	return data

/datum/vore_look/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["unsaved_changes"] = unsaved_changes
	data["setup"] = is_setup()
	data["active_tab"] = active_tab
	data["presets"] = preset_colors || ""
	var/list/merged_1 = ui_data_datum_vore_look(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /datum/vore_look's window data.
/datum/vore_look/proc/ui_data_datum_vore_look(mob/user, datum/tgui/_ui, datum/tgui_state/_state) as /list /*returns: list(text = json)*/
	var/list/data = list()

	if(!host())
		return data

	// General Data
	data["persist_edit_mode"] = host().vore_prefs.persistend_edit_mode

	// Inisde Data (a setup body is in no belly)
	data["inside"] = is_setup() ? null : get_inside_data(host())

	data["host_mobtype"] = null
	data["show_pictures"] = null
	data["icon_overflow"] = null
	data["prey_abilities"] = null
	data["intent_data"] = null
	data["our_bellies"] = null
	data["selected"] = null
	data["soulcatcher"] = null
	data["abilities"] = null
	data["general_pref_data"] = null

	switch(active_tab)
		if(VORE_BELLY_TAB)
			data["active_vore_tab"] = active_vore_tab
			data["host_mobtype"] = get_host_mobtype(host())

			// Content Data
			data["show_pictures"] = show_pictures
			data["icon_overflow"] = icon_overflow

			// List of all our bellies
			data["our_bellies"] = get_vorebellies(host())

			// Selected belly data. TODO, split this into sub data per tab, we don't need all of this at once, ever!
			data["selected"] = get_selected_data(host())

		if(VORE_INSIDE_TAB)
			// Content Data
			data["show_pictures"] = show_pictures
			data["icon_overflow"] = icon_overflow
			var/atom/hostloc = host().loc
			// Allow VorePanel to show pred belly details even while indirectly inside
			if(isliving(host()))
				var/mob/living/human_host = host()
				hostloc = human_host.surrounding_belly()
			data["prey_abilities"] = get_prey_abilities(host(), hostloc)
			data["intent_data"] = get_intent_data(host(), hostloc)

		if(SOULCATCHER_TAB)
			// Soulcatcher and abilities
			data["our_bellies"] = get_vorebellies(host(), FALSE)
			data["soulcatcher"] = get_soulcatcher_data(host())
			data["abilities"] = get_ability_data(host())

		if(GENERAL_TAB)
			data["general_pref_data"] = get_general_data(host())
			data["our_bellies"] = get_vorebellies(host(), FALSE)

	return data

// A belly's settings: each attribute is a sub-action (panel_databackend/vorepanel_set_*attribute.dm) whose "val" has that attribute's own
// schema; the window sends "set_attribute"/"liq_set_attribute" with the attribute's name.
/datum/vore_look/proc/ui_act_set_attribute(datum/act/op/A, attribute as text, val /*: json */, msgtype /*: json */) as num
	var/mob/user = A.actor
	var/datum/tgui/ui = A.window_ui() || SStgui.get_open_ui(user, src) // the window the button was pressed in
	return vore_nested(user, "attr", attribute, list("val" = val, "msgtype" = msgtype), ui)

/datum/vore_look/proc/ui_act_liq_set_attribute(datum/act/op/A, attribute as text, val /*: json */, msgtype /*: json */) as num
	var/mob/user = A.actor
	var/datum/tgui/ui = A.window_ui() || SStgui.get_open_ui(user, src) // the window the button was pressed in
	return vore_nested(user, "liq", attribute, list("val" = val, "msgtype" = msgtype), ui)

/// One belly setting: refused without a selected belly; the belly reschedules after (turbo mode, liquid generation and other scheduled
/// settings may have changed). `ui` is the window the sub-action may ask in.
/datum/vore_look/proc/vore_nested(mob/user, namespace as text, attribute as text, list/data /*: list(text = json) */, datum/tgui/ui) as num
	if(!vore_selected_of(host()))
		tgui_alert_async(user, "No belly selected to modify.")
		return FALSE
	. = namespace == "attr" ? attr_subaction(attribute, data, user, ui) : liq_subaction(attribute, data, user, ui)
	vore_selected_of(host())?.belly_reschedule()

/datum/vore_look/proc/ui_act_change_tab(datum/act/op/A, tab as num) as num
	var/new_tab = tab
	if(isnum(new_tab))
		set_active_tab(new_tab)
	return TRUE

/datum/vore_look/proc/ui_act_change_vore_tab(datum/act/op/A, tab as num) as num
	var/new_tab = tab
	if(isnum(new_tab))
		set_active_vore_tab(new_tab)
	return TRUE

/datum/vore_look/proc/ui_act_change_message_option(datum/act/op/A, tab as num) as num
	var/new_tab = tab
	if(isnum(new_tab))
		set_message_option(new_tab)
		set_message_subtab(null)
		set_selected_message(null)
	return TRUE

/datum/vore_look/proc/ui_act_change_message_type(datum/act/op/A, tab as text) as num
	var/new_tab = tab
	if(istext(new_tab))
		set_message_subtab(new_tab)
		set_selected_message(null)
	return TRUE

/datum/vore_look/proc/ui_act_set_current_message(datum/act/op/A, tab as text) as num
	var/new_tab = tab
	if(istext(new_tab))
		set_selected_message(new_tab)
	return TRUE

/datum/vore_look/proc/ui_act_change_sc_message_option(datum/act/op/A, tab as text) as num
	var/new_tab = tab
	if(istext(new_tab))
		set_sc_message_subtab(new_tab)
	return TRUE

/datum/vore_look/proc/ui_act_change_aset_message_option(datum/act/op/A, tab as text) as num
	var/new_tab = tab
	if(istext(new_tab))
		set_aset_message_subtab(new_tab)
	return TRUE

/datum/vore_look/proc/ui_act_show_pictures(datum/act/op/A) as num
	set_show_pictures(!show_pictures)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_editmode_persistence(datum/act/op/A) as num
	host().vore_prefs.persistend_edit_mode = !host().vore_prefs.persistend_edit_mode
	return TRUE

/datum/vore_look/proc/ui_act_newbelly(datum/act/op/A, val as text) as num
	var/mob/user = A.actor
	if(length(host().vore_organs) >= BELLIES_MAX)
		return FALSE

	var/new_name = sanitize(val, BELLIES_NAME_MAX, FALSE, TRUE, FALSE)

	if(!new_name)
		return FALSE

	var/failure_msg
	if(length(new_name) > BELLIES_NAME_MAX || length(new_name) < BELLIES_NAME_MIN)
		failure_msg = "Entered belly name length invalid (must be longer than [BELLIES_NAME_MIN], no more than than [BELLIES_NAME_MAX])."
	else
		for(var/obj/belly/B as anything in host().vore_organs)
			if(lowertext(new_name) == lowertext(B.name))
				failure_msg = "No duplicate belly names, please."
				break

	if(failure_msg) //Something went wrong.
		tgui_alert_async(user, failure_msg, "Error!")
		return TRUE

	var/obj/belly/NB = new(host())
	NB.name = new_name
	set_vore_selected(host(), NB)
	//Ensures that new stomachs that are made have the same silicon overlay pref as the first stomach.
	if(LAZYLEN(host().vore_organs))
		var/obj/belly/belly_to_check = host().vore_organs[1]
		NB.silicon_belly_overlay_preference = belly_to_check.silicon_belly_overlay_preference
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_importpanel(datum/act/op/A) as num
	var/mob/user = A.actor
	var/datum/vore_look/import_panel/importPanel
	if(!importPanel)
		importPanel = new(host()) // the bellies this panel edits, not the viewer's own
		if(setup_for)
			rel_set(importPanel, nameof(importPanel.setup_for), setup_for)

	if(!importPanel)
		to_chat(user,span_notice("Import panel undefined: [importPanel]"))
		return FALSE

	importPanel.open_import_panel(user)
	return TRUE

/datum/vore_look/proc/ui_act_bellypick(datum/act/op/A, bellypick /*: /obj/belly */) as num
	if(isnull(bellypick))
		return FALSE
	set_vore_selected(host(), bellypick)
	return TRUE

/datum/vore_look/proc/ui_act_move_belly(datum/act/op/A, dir_arg as num) as num
	var/mob/user = A.actor
	var/dir = dir_arg
	if(LAZYLEN(host().vore_organs) <= 1)
		to_chat(user, span_warning("You can't sort bellies with only one belly to sort..."))
		return TRUE

	var/current_index = host().vore_organs.Find(vore_selected_of(host()))
	if(current_index)
		var/new_index = clamp(current_index + dir, 1, LAZYLEN(host().vore_organs))
		host().vore_organs.Swap(current_index, new_index)
		set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_saveprefs(datum/act/op/A) as num
	var/mob/user = A.actor
	var/datum/tgui/ui = A.window_ui() || SStgui.get_open_ui(user, src) // the window the button was pressed in
	return vore_save_preferences_step(ui, list())

/// Check Belly Liquid: the liquid in one of your bellies, asked and reported in chat.
/datum/vore_look/proc/ui_act_check_belly_liquid(datum/act/op/A) as num
	var/mob/living/user = A.actor
	if(!istype(user) || user != host())
		return OP_REFUSED
	user.vore_check_reagents()
	return OP_OK

/// Transfer Liquid: from a belly to another belly, a stomach, a person or a container.
/datum/vore_look/proc/ui_act_transfer_liquid(datum/act/op/A) as num
	var/mob/living/user = A.actor
	if(!istype(user) || user != host())
		return OP_REFUSED
	user.vore_transfer_reagents()
	return OP_OK

/// Fix Vore Effects: clears vore effects lingering after you left a belly.
/datum/vore_look/proc/ui_act_fix_vore_effects(datum/act/op/A) as num
	var/mob/living/user = A.actor
	if(!istype(user) || user != host())
		return OP_REFUSED
	user.fix_vore_effects()
	return OP_OK

/// X-Print Vorebelly Settings: your belly messages printed into chat for copying.
/datum/vore_look/proc/ui_act_print_belly_settings(datum/act/op/A) as num
	var/mob/living/user = A.actor
	if(!istype(user) || user != host())
		return OP_REFUSED
	user.vorebelly_printout()
	return OP_OK

/datum/vore_look/proc/ui_act_reloadprefs(datum/act/op/A) as num
	if(A.step_value("reload") != "Reload")
		return FALSE
	return vore_reload_preferences_apply(A.actor)

/datum/vore_look/proc/ui_act_loadprefsfromslot(datum/act/op/A) as num
	if(A.step_value("load") != "Load")
		return FALSE
	return vore_load_preferences_apply()
//"Belly HTML Export Earlyport"

/datum/vore_look/proc/ui_act_exportpanel(datum/act/op/A) as num
	var/mob/user = A.actor
	if(!user)
		return FALSE

	var/datum/vore_look/export_panel/exportPanel
	if(!exportPanel)
		exportPanel = new(host()) // the bellies this panel edits, not the viewer's own
		if(setup_for)
			rel_set(exportPanel, nameof(exportPanel.setup_for), setup_for)

	if(!exportPanel)
		to_chat(user,span_notice("Export panel undefined: [exportPanel]"))
		return FALSE

	exportPanel.open_export_panel(user)

	return TRUE

/datum/vore_look/proc/ui_act_toggle_dropnom_pred(datum/act/op/A) as num
	pref_toggle(host(), PREF_SPONT_PRED)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_dropnom_prey(datum/act/op/A) as num
	pref_toggle(host(), PREF_SPONT_PREY)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_afk_pred(datum/act/op/A) as num
	pref_toggle(host(), PREF_AFK_PRED)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_afk_prey(datum/act/op/A) as num
	pref_toggle(host(), PREF_AFK_PREY)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_latejoin_vore(datum/act/op/A) as num
	pref_toggle(host(), PREF_LATEJOIN_PRED)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_latejoin_prey(datum/act/op/A) as num
	pref_toggle(host(), PREF_LATEJOIN_PREY)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_allow_spontaneous_tf(datum/act/op/A) as num
	pref_toggle(host(), PREF_TRANSFORM)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_capture_crystal(datum/act/op/A) as num
	pref_toggle(host(), PREF_CAPTURE_CRYSTAL)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_borg_petting(datum/act/op/A) as num
	pref_toggle(host(), PREF_BORG_PETTING)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_digest(datum/act/op/A) as num
	pref_toggle(host(), PREF_DIGEST)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_allowtemp(datum/act/op/A) as num
	pref_toggle(host(), PREF_BELLY_TEMP)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_global_privacy(datum/act/op/A) as num
	host().vore_prefs.eating_privacy_global = !host().vore_prefs.eating_privacy_global
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_death_privacy(datum/act/op/A) as num
	host().vore_prefs.vore_death_privacy = !host().vore_prefs.vore_death_privacy
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_mimicry(datum/act/op/A) as num
	pref_toggle(host(), PREF_MIMICRY)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_devour(datum/act/op/A) as num
	pref_toggle(host(), PREF_DEVOUR)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_resize(datum/act/op/A) as num
	pref_toggle(host(), PREF_RESIZE)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_feed(datum/act/op/A) as num
	pref_toggle(host(), PREF_FEED)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_absorbable(datum/act/op/A) as num
	pref_toggle(host(), PREF_ABSORB)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_leaveremains(datum/act/op/A) as num
	host().vore_prefs.digest_leave_remains = !host().vore_prefs.digest_leave_remains
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_mobvore(datum/act/op/A) as num
	pref_toggle(host(), PREF_MOB_VORE)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_steppref(datum/act/op/A) as num
	pref_toggle(host(), PREF_STEP)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_pickuppref(datum/act/op/A) as num
	pref_toggle(host(), PREF_PICKUP)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_strippref(datum/act/op/A) as num
	pref_toggle(host(), PREF_STRIP)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_contaminate_pref(datum/act/op/A) as num
	pref_toggle(host(), PREF_AFFECT_WORN)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_allow_mind_transfer(datum/act/op/A) as num
	pref_toggle(host(), PREF_MIND_TRANSFER)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_healbelly(datum/act/op/A) as num
	pref_toggle(host(), PREF_HEAL)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_fx(datum/act/op/A) as num
	host().vore_prefs.show_vore_fx = !host().vore_prefs.show_vore_fx
	if (isbelly(host().loc))
		var/obj/belly/B = host().loc
		B.vore_fx(host())
	else
		host().clear_fullscreen("belly")
		host().belly_overlay_window()?.hide() // hide TGUI belly overlay
	if(!host().hud_used.hud_shown)
		host().toggle_hud_vis()
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_noisy(datum/act/op/A) as num
	host().vore_prefs.noisy = !host().vore_prefs.noisy
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_set_max_voreoverlay_alpha(datum/act/op/A, val as num) as num
	var/new_alpha = CLAMP(val, 0, 255)
	host().vore_prefs.max_voreoverlay_alpha = new_alpha
	if (isbelly(host().loc))
		var/obj/belly/B = host().loc
		B.vore_fx(host())
	set_unsaved_changes(TRUE)
	return TRUE
// liquid belly code

/datum/vore_look/proc/ui_act_toggle_liq_rec(datum/act/op/A) as num
	pref_toggle(host(), PREF_REAGENTS_RECEIVE)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_liq_giv(datum/act/op/A) as num
	pref_toggle(host(), PREF_REAGENTS_GIVE)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_liq_apply(datum/act/op/A) as num
	pref_toggle(host(), PREF_REAGENTS_APPLY)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_autotransferable(datum/act/op/A) as num
	var/mob/vore_host = host()
	var/new_autotransfer = !STATE_PEEK(vore_host, movable_misc, autotransferable)
	STATE_SET(vore_host, movable_misc, autotransferable, new_autotransfer)
	set_unsaved_changes(TRUE)
	return TRUE
//Belch code

/datum/vore_look/proc/ui_act_toggle_noisy_full(datum/act/op/A) as num
	host().vore_prefs.noisy_full = !host().vore_prefs.noisy_full
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_drop_vore(datum/act/op/A) as num
	pref_toggle(host(), PREF_DROP_VORE)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_slip_vore(datum/act/op/A) as num
	pref_toggle(host(), PREF_SLIP_VORE)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_stumble_vore(datum/act/op/A) as num
	pref_toggle(host(), PREF_STUMBLE_VORE)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_throw_vore(datum/act/op/A) as num
	pref_toggle(host(), PREF_THROW_VORE)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_phase_vore(datum/act/op/A) as num
	pref_toggle(host(), PREF_PHASE_VORE)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_food_vore(datum/act/op/A) as num
	pref_toggle(host(), PREF_FOOD_VORE)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_consume_liquid_belly(datum/act/op/A) as num
	pref_toggle(host(), PREF_CONSUME_LIQUID)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_digest_pain(datum/act/op/A) as num
	host().vore_prefs.digest_pain = !host().vore_prefs.digest_pain
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_switch_selective_mode_pref(datum/act/op/A, val as text) as num
	var/new_selective_preference = val
	if(new_selective_preference == host().vore_prefs.selective_preference)
		return FALSE
	host().vore_prefs.selective_preference = new_selective_preference
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_switch_strip_mode_pref(datum/act/op/A, val as num) as num
	var/new_size_strip_pref = val
	new_size_strip_pref = clamp(new_size_strip_pref, SIZESTRIP_NONE, SIZESTRIP_ALL)
	if(new_size_strip_pref == host().vore_prefs.size_strip_preference)
		return FALSE
	host().vore_prefs.size_strip_preference = new_size_strip_pref
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_nutrition_ex(datum/act/op/A) as num
	host().vore_prefs.nutrition_message_visible = !host().vore_prefs.nutrition_message_visible
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_weight_ex(datum/act/op/A) as num
	host().vore_prefs.weight_message_visible = !host().vore_prefs.weight_message_visible
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_set_vs_color(datum/act/op/A, attribute as text, val as text) as num
	var/belly_choice = attribute
	if(!(belly_choice in living_rules_of(host()).vore_icon_bellies))
		return FALSE
	var/newcolor = sanitize_hexcolor(lowertext(val))
	if(!newcolor)
		return FALSE
	var/datum/record/vore_prefs/prefs = host().vore_prefs
	prefs.vore_sprite_color[belly_choice] = newcolor
	record_changed(prefs, nameof(prefs.vore_sprite_color))
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_vs_multiply(datum/act/op/A, attribute as text) as num
	var/belly_choice = attribute
	if(!(belly_choice in living_rules_of(host()).vore_icon_bellies))
		return FALSE
	var/datum/record/vore_prefs/prefs = host().vore_prefs
	if(!prefs.vore_sprite_multiply[belly_choice])
		prefs.vore_sprite_multiply[belly_choice] = TRUE
	else
		prefs.vore_sprite_multiply[belly_choice] = !prefs.vore_sprite_multiply[belly_choice]
	record_changed(prefs, nameof(prefs.vore_sprite_multiply))
	set_unsaved_changes(TRUE)
	return TRUE
//vore sprites color

/datum/vore_look/proc/ui_act_set_belly_rub(datum/act/op/A, val as text) as num
	var/rub_target = html_encode(val)
	if(rub_target == "Current Selected")
		host().vore_prefs.belly_rub_target = null
	else
		host().vore_prefs.belly_rub_target = rub_target
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_no_latejoin_vore_warning(datum/act/op/A) as num
	host().vore_prefs.no_latejoin_vore_warning = !host().vore_prefs.no_latejoin_vore_warning
	if(host().vore_prefs.no_latejoin_vore_warning_persists)
		set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_no_latejoin_prey_warning(datum/act/op/A) as num
	host().vore_prefs.no_latejoin_prey_warning = !host().vore_prefs.no_latejoin_prey_warning
	if(host().vore_prefs.no_latejoin_prey_warning_persists)
		set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_adjust_no_latejoin_vore_warning_time(datum/act/op/A, new_pred_time as num) as num
	host().vore_prefs.no_latejoin_vore_warning_time = new_pred_time
	if(host().vore_prefs.no_latejoin_vore_warning_persists)
		set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_adjust_no_latejoin_prey_warning_time(datum/act/op/A, new_prey_time as num) as num
	host().vore_prefs.no_latejoin_prey_warning_time = new_prey_time
	if(host().vore_prefs.no_latejoin_prey_warning_persists)
		set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_no_latejoin_vore_warning_persists(datum/act/op/A) as num
	host().vore_prefs.no_latejoin_vore_warning_persists = !host().vore_prefs.no_latejoin_vore_warning_persists
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_no_latejoin_prey_warning_persists(datum/act/op/A) as num
	host().vore_prefs.no_latejoin_prey_warning_persists = !host().vore_prefs.no_latejoin_prey_warning_persists
	set_unsaved_changes(TRUE)
	return TRUE
//Soulcatcher prefs

/datum/vore_look/proc/ui_act_toggle_soulcatcher_allow_capture(datum/act/op/A) as num
	pref_toggle(host(), PREF_SOUL_CAPTURE)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_soulcatcher_allow_transfer(datum/act/op/A) as num
	pref_toggle(host(), PREF_SOUL_TRANSFER)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_soulcatcher_allow_takeover(datum/act/op/A) as num
	pref_toggle(host(), PREF_SOUL_TAKEOVER)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_soulcatcher_allow_deletion(datum/act/op/A) as num
	// Off, then deletion with a warning, then deletion without one, then off again.
	var/mob/vore_host = host()
	var/current_number = (pref_setting(vore_host, PREF_SOUL_DELETE) == PREF_YES) + (pref_setting(vore_host, PREF_SOUL_DELETE_INSTANT) == PREF_YES)
	switch(current_number)
		if(0)
			pref_set(vore_host, PREF_SOUL_DELETE, PREF_YES)
		if(1)
			pref_set(vore_host, PREF_SOUL_DELETE_INSTANT, PREF_YES)
		if(2)
			pref_set(vore_host, PREF_SOUL_DELETE, PREF_NO)
			pref_set(vore_host, PREF_SOUL_DELETE_INSTANT, PREF_NO)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_adjust_own_size(datum/act/op/A, new_mob_size as num) as num
	var/new_size = new_mob_size
	new_size = clamp(new_size, RESIZE_MINIMUM_DORMS, RESIZE_MAXIMUM_DORMS)
	if(istype(host(), /mob/living))
		var/mob/living/living_host = host()
		if(new_size == living_host.size_multiplier)
			return FALSE
		if(nutrition_of(living_host) >= VORE_RESIZE_COST)
			living_host.adjust_nutrition(-VORE_RESIZE_COST)
			living_host.resize(new_size, uncapped = living_host.has_large_resize_bounds(), ignore_prefs = TRUE)
	return TRUE
//Soulcatcher functions

/datum/vore_look/proc/ui_act_soulcatcher_release_all(datum/act/op/A) as num
	host().soulgem.release_mobs()
	return TRUE

/datum/vore_look/proc/ui_act_soulcatcher_erase_all(datum/act/op/A) as num
	host().soulgem.erase_mobs()
	return TRUE

/datum/vore_look/proc/ui_act_soulcatcher_release(datum/act/op/A) as num
	host().soulgem.release_selected()
	return TRUE

/datum/vore_look/proc/ui_act_soulcatcher_transfer(datum/act/op/A) as num
	host().soulgem.transfer_selected()
	return TRUE

/datum/vore_look/proc/ui_act_soulcatcher_delete(datum/act/op/A) as num
	host().soulgem.delete_selected()
	return TRUE

/datum/vore_look/proc/ui_act_soulcatcher_transfer_control(datum/act/op/A) as num
	host().soulgem.take_control_selected()
	return TRUE

/datum/vore_look/proc/ui_act_soulcatcher_release_control(datum/act/op/A) as num
	host().soulgem.take_control_owner()
	return TRUE

/datum/vore_look/proc/ui_act_soulcatcher_select(datum/act/op/A, selected_soul_arg /*: /mob */) as num
	if(isnull(selected_soul_arg))
		return FALSE
	var/mob/picked_soul = selected_soul_arg
	if(picked_soul && (picked_soul in host().soulgem.brainmobs))
		rel_set(host().soulgem, nameof(/obj/soulgem::selected_soul), picked_soul)
	return TRUE
//Soulcatcher settings

/datum/vore_look/proc/ui_act_soulcatcher_toggle(datum/act/op/A) as num
	host().soulgem.toggle_setting(SOULGEM_ACTIVE)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_soulcatcher_sfx(datum/act/op/A, val /*: /obj */) as num
	var/obj/belly = val
	if(!istype(belly))
		host().soulgem.update_linked_belly(null)
		return TRUE
	host().soulgem.update_linked_belly(belly)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_self_catching(datum/act/op/A) as num
	host().soulgem.toggle_setting(NIF_SC_CATCHING_ME)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_prey_catching(datum/act/op/A) as num
	host().soulgem.toggle_setting(NIF_SC_CATCHING_OTHERS)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_drain_catching(datum/act/op/A) as num
	host().soulgem.toggle_setting(SOULGEM_CATCHING_DRAIN)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_ghost_catching(datum/act/op/A) as num
	host().soulgem.toggle_setting(SOULGEM_CATCHING_GHOSTS)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_ext_hearing(datum/act/op/A) as num
	host().soulgem.toggle_setting(NIF_SC_ALLOW_EARS)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_ext_vision(datum/act/op/A) as num
	host().soulgem.toggle_setting(NIF_SC_ALLOW_EYES)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_mind_backup(datum/act/op/A) as num
	host().soulgem.toggle_setting(NIF_SC_BACKUPS)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_sr_projecting(datum/act/op/A) as num
	host().soulgem.toggle_setting(NIF_SC_PROJECTING)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_vore_sfx(datum/act/op/A) as num
	host().soulgem.toggle_setting(SOULGEM_SHOW_VORE_SFX)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_toggle_sr_vision(datum/act/op/A) as num
	host().soulgem.toggle_setting(SOULGEM_SEE_SR_SOULS)
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_soulcatcher_rename(datum/act/op/A, val as text) as num
	var/new_name = val
	if(!host().soulgem.rename(new_name))
		return FALSE
	set_unsaved_changes(TRUE)
	return TRUE

/datum/vore_look/proc/ui_act_sc_interior_message(datum/act/op/A, val) as num
	var/new_flavor = val
	if(new_flavor)
		set_unsaved_changes(TRUE)
		host().soulgem.adjust_interior(new_flavor)
	return TRUE

/datum/vore_look/proc/ui_act_sc_capture_meesage(datum/act/op/A, val) as num
	var/message = val
	if(message)
		set_unsaved_changes(TRUE)
		host().soulgem.set_custom_message(message, SC_CAPTURE_MEESAGE)
	return TRUE

/datum/vore_look/proc/ui_act_sc_transit_message(datum/act/op/A, val) as num
	var/message = val
	if(message)
		set_unsaved_changes(TRUE)
		host().soulgem.set_custom_message(message, SC_TRANSIT_MESSAGE)
	return TRUE

/datum/vore_look/proc/ui_act_sc_release_message(datum/act/op/A, val) as num
	var/message = val
	if(message)
		set_unsaved_changes(TRUE)
		host().soulgem.set_custom_message(message, SC_RELEASE_MESSAGE)
	return TRUE

/datum/vore_look/proc/ui_act_sc_transfere_message(datum/act/op/A, val) as num
	var/message = val
	if(message)
		set_unsaved_changes(TRUE)
		host().soulgem.set_custom_message(message, SC_TRANSFERE_MESSAGE)
	return TRUE

/datum/vore_look/proc/ui_act_sc_delete_message(datum/act/op/A, val) as num
	var/message = val
	if(message)
		set_unsaved_changes(TRUE)
		host().soulgem.set_custom_message(message, SC_DELETE_MESSAGE)
	return TRUE

/datum/vore_look/proc/ui_act_preset(datum/act/op/A, color as text, index_arg as num) as num
	var/raw_data = lowertext(color)
	var/index = index_arg
	var/list/entries /*: list(null|text) */ = splittext(preset_colors, ";")
	while(LAZYLEN(entries) < 20)
		entries += "#FFFFFF"
	if(LAZYLEN(entries) > 20)
		entries.Cut(21)
	var/hex = sanitize_hexcolor(raw_data)
	if (!hex || !isnum(index) || entries[index] == hex)
		return
	entries[index] = hex
	set_preset_colors(entries.Join(";"))
	// A window writes the presets to the player's preferences when it closes (tgui_close()); setup mode has no window of its own.
	setup_for?.write_preference_by_type(/datum/preference/text/preset_colors, preset_colors)
	return TRUE

/datum/vore_look/proc/ui_act_pick_from_inside(datum/act/op/A, pick /*: /atom/movable */, belly /*: /obj/belly */, option as text) as num
	var/mob/user = A.actor
	if(isnull(pick))
		return FALSE
	if(isnull(belly))
		return FALSE
	var/answered = A.step_value("a1") || A.step_value("a2") // asked when the window's option was none of the choices
	if(answered)
		option = answered
	return pick_from_inside(user, list("pick" = pick, "belly" = belly, "option" = option))

/// The pick inside someone else is a mob and the window gave no valid option: ask what to do to them.
/datum/vore_look/proc/asks_inside_mob(datum/act/op/A) as num
	var/atom/movable/target = A.arg("pick")
	var/obj/belly/OB = A.arg("belly")
	var/mob/user = A.actor
	if(!(target in OB) || !(user in OB) || !isliving(target))
		return FALSE
	return !(A.arg("option") in list("Examine","Help Out","Devour"))

/// The pick inside someone else is an item and the window gave no valid option: ask what to do to it.
/datum/vore_look/proc/asks_inside_item(datum/act/op/A) as num
	var/atom/movable/target = A.arg("pick")
	var/obj/belly/OB = A.arg("belly")
	var/mob/user = A.actor
	if(!(target in OB) || !(user in OB) || isliving(target) || !isitem(target))
		return FALSE
	return !(A.arg("option") in list("Examine","Use Hand"))

/// Host is inside someone else, and is trying to interact with something else inside that person.
/datum/vore_look/proc/pick_from_inside(mob/user, list/params /*: record(pick=/atom/movable, belly=/obj/belly, option=text) */) as num
	var/atom/movable/target = params["pick"]
	var/obj/belly/OB = params["belly"]

	if(!(target in OB))
		return TRUE // Aren't here anymore, need to update menu

	var/intent = "Examine"
	// Only allow indirect belly viewers to examine
	if(user in OB)
		if(isliving(target))
			if(params["option"] in list("Examine","Help Out","Devour"))
				intent = params["option"]

		else if(isitem(target))
			if(params["option"] in list("Examine","Use Hand"))
				intent = params["option"]
	//End of indirect vorefx changes

	switch(intent)
		if("Examine") //Examine a mob inside another mob
			var/list/results = target.examine(host())
			if(!results || !results.len)
				results = list("You were unable to examine that. Tell a developer!")
			to_chat(user, jointext(results, "<br>"))
			if(isliving(target))
				var/mob/living/ourtarget = target
				ourtarget.chat_healthbar(user, TRUE)
			return TRUE

		if("Use Hand")
			if(host().stat)
				to_chat(user, span_warning("You can't do that in your state!"))
				return TRUE

			input_submit(new /datum/input_event/click(host(), target))
			return TRUE

	if(!isliving(target))
		return FALSE

	var/mob/living/M = target
	switch(intent)
		if("Help Out") //Help the inside-mob out
			if(host().stat || host().absorbed || M.absorbed)
				to_chat(user, span_warning("You can't do that in your state!"))
				return TRUE

			to_chat(user,span_vnotice("[span_green("You begin to push [M] to freedom!")]"))
			to_chat(M,span_vnotice("[host()] begins to push you to freedom!"))
			to_chat(OB.owner,span_vwarning("Someone is trying to escape from inside you!"))
			after(OB, 5 SECONDS, TYPE_PROC_REF(/obj/belly, help_out_done), with = list(user, M, host()))
			return TRUE

		if("Devour") //Eat the inside mob
			if(host().absorbed || host().stat)
				to_chat(user,span_warning("You can't do that in your state!"))
				return TRUE

			if(!vore_selected_of(host()))
				to_chat(user,span_warning("Pick a belly on yourself first!"))
				return TRUE

			var/obj/belly/TB = vore_selected_of(host())
			to_chat(user,span_vwarning("You begin to [lowertext(TB.vore_verb)] [M] into your [lowertext(TB.name)]!"))
			to_chat(M,span_vwarning("[host()] begins to [lowertext(TB.vore_verb)] you into their [lowertext(TB.name)]!"))
			to_chat(OB.owner,span_vwarning("Someone inside you is eating someone else!"))

			//Not a timed action: in a stomach, weird things abound.
			after(OB, TB.nonhuman_prey_swallow_time, TYPE_PROC_REF(/obj/belly, inner_devour_done), with = list(user, M, host(), TB))

/// A mob inside this belly helped `M` out (vore panel), after the wait.
/obj/belly/proc/help_out_done(mob/user, mob/living/M, mob/living/host) as null
	if(!(M?.loc == src))
		return
	if(prob(33))
		release_specific_contents(M)
		to_chat(user,span_vnotice("[span_green("You manage to help [M] to safety!")]"))
		to_chat(M, span_vnotice("[span_green("[host] pushes you free!")]"))
		to_chat(owner,span_valert("[M] forces free of the confines of your body!"))
	else
		to_chat(user,span_valert("[M] slips back down inside despite your efforts."))
		to_chat(M,span_valert("Even with [host]'s help, you slip back inside again."))
		to_chat(owner,span_vnotice("[span_green("Your body efficiently shoves [M] back where they belong.")]"))

/// A mob inside this belly ate `M` into its own belly `TB` (vore panel), after the wait.
/obj/belly/proc/inner_devour_done(mob/user, mob/living/M, mob/living/host, obj/belly/TB) as null
	if(TB && (host?.loc == src) && (M?.loc == src)) //Make sure they're still here.
		to_chat(user,span_vwarning("You manage to [lowertext(TB.vore_verb)] [M] into your [lowertext(TB.name)]!"))
		to_chat(M,span_vwarning("[host] manages to [lowertext(TB.vore_verb)] you into their [lowertext(TB.name)]!"))
		to_chat(owner,span_vwarning("Someone inside you has eaten someone else!"))
		if(M.absorbed)
			M.set_absorbed(FALSE)
			handle_absorb_langs(M, owner)
		TB.nom_atom(M)

/datum/vore_look/proc/ui_act_pick_from_outside(datum/act/op/A, pickall as num, intent as text, val /*: /obj/belly */, pick /*: /atom/movable */, option as text, targetBelly /*: /obj/belly */) as num
	var/mob/user = A.actor
	if(isnull(val))
		return FALSE
	if(isnull(pick))
		return FALSE
	if(isnull(targetBelly))
		return FALSE
	return pick_from_outside(A, user, list("pickall" = pickall, "intent" = intent, "val" = val, "pick" = pick, "option" = option, "targetBelly" = targetBelly))

/// What the host can do with `target` in the selected belly.
/datum/vore_look/proc/pick_options_for(atom/movable/target) as /list /*returns: list(text)*/
	var/list/available_options /*: list(text) */ = list("Examine", "Eject", "Launch", "Move", "Transfer")
	if(ishuman(target))
		available_options += "Transform"
		available_options += "Health Check"
	if(isobserver(target) || istype(target,/obj/item/mmi))
		available_options += "Reform"

	if(isliving(target))
		var/mob/living/datarget = target
		if(datarget.client)
			available_options += "Process"
		available_options += "Health"
	return available_options

/// The single pick (not an [All] choice) is still in the selected belly: the pick reaches the intent switch.
/datum/vore_look/proc/pick_is_open(datum/act/op/A) as num
	if(A.arg("pickall"))
		return FALSE
	var/atom/movable/target = A.arg("pick")
	return (target in vore_selected_of(host()))

/// The intent: the window's option when it is one of the choices, else the answer to the question.
/datum/vore_look/proc/pick_intent(datum/act/op/A) as text
	var/option = A.arg("option")
	if(option in pick_options_for(A.arg("pick")))
		return option
	return A.step_value("a1")

/datum/vore_look/proc/asks_pick(datum/act/op/A) as num
	return pick_is_open(A) && !(A.arg("option") in pick_options_for(A.arg("pick")))

/datum/vore_look/proc/pick_question(datum/act/op/A) as text
	var/atom/movable/target = A.arg("pick")
	return "What would you like to do with [target]?"

/datum/vore_look/proc/pick_choices(datum/act/op/A) as /list /*returns: list(text)*/
	return pick_options_for(A.arg("pick"))

/datum/vore_look/proc/asks_move(datum/act/op/A) as num
	if(!pick_is_open(A) || pick_intent(A) != "Move" || host().stat)
		return FALSE
	return !(A.arg("targetBelly") in host().vore_organs)

/datum/vore_look/proc/move_question(datum/act/op/A) as text
	var/atom/movable/target = A.arg("pick")
	return "Move [target] where?"

/datum/vore_look/proc/move_choices(datum/act/op/A) as /list /*returns: list(/obj/belly)*/
	return host().vore_organs

/// The adjacent mobs that take feeding and have bellies.
/datum/vore_look/proc/transfer_candidates() as /list /*returns: list(/mob/living)*/
	var/list/viable_candidates /*: list(/mob/living) */ = list()
	for(var/mob/living/candidate in exterior_range(1, host()))
		if(istype(candidate) && !(candidate == host()))
			if(length(candidate.vore_organs) && pref_allowed(candidate, host(), PREF_FEED) && !nature_of(candidate).no_vore)
				viable_candidates += candidate
	return viable_candidates

/datum/vore_look/proc/transfer_candidates_of(datum/act/op/A) as /list /*returns: list(/mob/living)*/
	return transfer_candidates()

/datum/vore_look/proc/asks_transfer_who(datum/act/op/A) as num
	if(!pick_is_open(A) || pick_intent(A) != "Transfer" || host().stat)
		return FALSE
	return length(transfer_candidates()) > 0

/// The predator picked to receive the target, when still in reach: the one asked to accept.
/datum/vore_look/proc/transfer_receiver(datum/act/op/A) as /mob/living
	var/mob/living/belly_owner = A.step_value("a3")
	if(!belly_owner || !(belly_owner in exterior_range(1, host())))
		return null
	return belly_owner

/datum/vore_look/proc/asks_transfer_belly(datum/act/op/A) as num
	if(!asks_transfer_who(A))
		return FALSE
	var/mob/living/belly_owner = A.step_value("a3")
	return belly_owner && (belly_owner in exterior_range(1, host()))

/datum/vore_look/proc/transfer_belly_choices(datum/act/op/A) as /list /*returns: list(/obj/belly)*/
	var/mob/living/belly_owner = A.step_value("a3")
	return belly_owner.vore_organs

/datum/vore_look/proc/asks_transfer_offer(datum/act/op/A) as num|text
	if(!asks_transfer_belly(A))
		return FALSE
	var/atom/movable/target = A.arg("pick")
	var/mob/living/belly_owner = A.step_value("a3")
	return A.step_value("a4") && (target in vore_selected_of(host())) && belly_owner != host()

/datum/vore_look/proc/transfer_offer_question(datum/act/op/A) as text
	var/atom/movable/target = A.arg("pick")
	var/obj/belly/choice = A.step_value("a4")
	return "[host()] is trying to transfer [target] from their [lowertext(vore_selected_of(host()).name)] into your [lowertext(choice.name)]. Do you accept?"

/// How the host can process `ourtarget` instantly (Cancel last), empty when it cannot.
/datum/vore_look/proc/process_options_of(mob/living/ourtarget) as /list /*returns: list(text)*/
	var/list/process_options /*: list(text) */ = list()

	if(pref_allowed(ourtarget, host(), PREF_DIGEST, PREF_ROLE_PREY))
		process_options += "Digest"
		process_options += "Break Bone"

	if(pref_allowed(ourtarget, host(), PREF_ABSORB, PREF_ROLE_PREY))
		process_options += "Absorb"

	process_options += "Knockout" //Can't think of any mechanical prefs that would restrict this. Even if they are already asleep, you may want to make it permanent.

	if(process_options.len)
		process_options += "Cancel"
	return process_options

/datum/vore_look/proc/asks_process(datum/act/op/A) as num
	if(!pick_is_open(A) || pick_intent(A) != "Process")
		return FALSE
	var/mob/living/ourtarget = A.arg("pick")
	return isliving(ourtarget) && length(process_options_of(ourtarget)) > 0

/datum/vore_look/proc/process_question(datum/act/op/A) as text
	var/atom/movable/target = A.arg("pick")
	return "How would you prefer to process \the [target]? This will perform the given action instantly if the prey accepts."

/datum/vore_look/proc/process_choices(datum/act/op/A) as /list /*returns: list(text)*/
	return process_options_of(A.arg("pick"))

/// Host is trying to interact with something in host's belly (its questions are the op's steps).
/datum/vore_look/proc/pick_from_outside(datum/act/op/A, mob/user, list/params /*: record(pickall=num, intent=text, val=/obj/belly, pick=/atom/movable, option=text, targetBelly=/obj/belly) */) as num
	var/intent

	if(params["pickall"])
		return pick_all_from_outside(user, params)

	var/atom/movable/target = params["pick"]
	if(!(target in vore_selected_of(host())))
		return TRUE // Not in our X anymore, update UI
	var/list/available_options /*: list(text) */ = pick_options_for(target)
	if((params["option"] in available_options))
		intent = params["option"]
	else
		intent = A.step_value("a1")
	switch(intent)
		if("Examine")
			return pick_examine(user, target, params)
		if("Eject")
			return pick_eject(user, target, params)
		if("Launch")
			return pick_launch(user, target, params)
		if("Move")
			return pick_move(A, user, target, params)
		if("Transfer")
			return pick_transfer(A, user, target, params)
		if("Transform")
			return pick_transform(user, target, params)
		if("Reform")
			return pick_reform(user, target, params)
		if("Health")
			return pick_health(user, target, params)
		if("Process")
			return pick_process(A, user, target, params)
		if("Health Check")
			return pick_health_check(user, target, params)

/// The [All] choices: eject or move everything in the selected belly.
/datum/vore_look/proc/pick_all_from_outside(mob/user, params /*: record(pickall=num, intent=text, val=/obj/belly, pick=/atom/movable, option=text, targetBelly=/obj/belly) */) as num
	switch(params["intent"])
		if("eject_all")
			if(host().stat)
				to_chat(user,span_warning("You can't do that in your state!"))
				return TRUE

			vore_selected_of(host()).release_all_contents()
			return TRUE

		if("move_all")
			if(host().stat)
				to_chat(user,span_warning("You can't do that in your state!"))
				return TRUE

			var/obj/belly/choice = params["val"]
			if(!choice)
				return FALSE

			for(var/atom/movable/target in vore_selected_of(host()))
				to_chat(target,span_vwarning("You're squished from [host()]'s [lowertext(vore_selected_of(host()))] to their [lowertext(choice.name)]!"))
				// Send the transfer message to indirect targets as well. Slightly different message because why not.
				to_chat(vore_selected_of(host()).get_belly_surrounding(target.contents),span_warning("You're squished along with [target] from [host()]'s [lowertext(vore_selected_of(host()))] to their [lowertext(choice.name)]!"))
				vore_selected_of(host()).transfer_contents(target, choice, TRUE)
			vore_selected_of(host()).handle_visual_update()
			return TRUE
	return FALSE

/// "Examine": Examine the prey and show its health bar.
/datum/vore_look/proc/pick_examine(mob/user, atom/movable/target, params /*: record(pickall=num, intent=text, val=/obj/belly, pick=/atom/movable, option=text, targetBelly=/obj/belly) */) as num
	var/list/results = target.examine(host())
	if(!results || !results.len)
		results = list("You were unable to examine that. Tell a developer!")
	to_chat(user, jointext(results, "<br>"))
	if(isliving(target))
		var/mob/living/ourtarget = target
		ourtarget.chat_healthbar(user, TRUE)
	return TRUE

/// "Eject": Release the prey.
/datum/vore_look/proc/pick_eject(mob/user, atom/movable/target, params /*: record(pickall=num, intent=text, val=/obj/belly, pick=/atom/movable, option=text, targetBelly=/obj/belly) */) as num
	if(host().stat)
		to_chat(user,span_warning("You can't do that in your state!"))
		return TRUE

	vore_selected_of(host()).release_specific_contents(target)
	return TRUE

/// "Launch": Release the prey and throw it.
/datum/vore_look/proc/pick_launch(mob/user, atom/movable/target, params /*: record(pickall=num, intent=text, val=/obj/belly, pick=/atom/movable, option=text, targetBelly=/obj/belly) */) as num
	if(host().stat)
		to_chat(user, span_warning("You can't do that in your state!"))
		return TRUE

	vore_selected_of(host()).release_specific_contents(target)
	target.throw_at(get_edge_target_turf(host(), host().dir), 3, 1, host())
	host().visible_message(span_danger("[host()] launches [target]!"), chat_type = MESSAGE_TYPE_VORE)
	return TRUE

/// "Move": Move the prey to another of our bellies.
/datum/vore_look/proc/pick_move(datum/act/op/A, mob/user, atom/movable/target, params /*: record(pickall=num, intent=text, val=/obj/belly, pick=/atom/movable, option=text, targetBelly=/obj/belly) */) as num
	if(host().stat)
		to_chat(user,span_warning("You can't do that in your state!"))
		return TRUE
	var/obj/belly/choice = params["targetBelly"]
	if(!(choice in host().vore_organs))
		choice = A.step_value("a2")
	if(!choice || !(target in vore_selected_of(host())))
		return TRUE
	to_chat(target,span_vwarning("You're squished from [host()]'s [lowertext(vore_selected_of(host()).name)] to their [lowertext(choice.name)]!"))
	// Send the transfer message to indirect targets as well. Slightly different message because why not.
	to_chat(vore_selected_of(host()).get_belly_surrounding(target.contents),span_warning("You're squished along with [target] from [host()]'s [lowertext(vore_selected_of(host()))] to their [lowertext(choice.name)]!"))
	vore_selected_of(host()).transfer_contents(target, choice)

/// "Transfer": Offer the prey to an adjacent predator's belly.
/datum/vore_look/proc/pick_transfer(datum/act/op/A, mob/user, atom/movable/target, params /*: record(pickall=num, intent=text, val=/obj/belly, pick=/atom/movable, option=text, targetBelly=/obj/belly) */) as num
	if(host().stat)
		to_chat(user,span_warning("You can't do that in your state!"))
		return TRUE

	var/mob/living/belly_owner = host()

	var/list/viable_candidates /*: list(/mob/living) */ = transfer_candidates()
	if(!viable_candidates.len)
		to_chat(user, span_notice("There are no viable candidates around you!"))
		return TRUE
	belly_owner = A.step_value("a3")

	if(!belly_owner || !(belly_owner in exterior_range(1, host())))
		return TRUE

	var/obj/belly/choice = A.step_value("a4")
	if(!choice || !(target in vore_selected_of(host())) || !belly_owner || !(belly_owner in exterior_range(1, host())))
		return TRUE

	if(belly_owner != host())
		to_chat(user, span_vnotice("Transfer offer sent. Await their response."))
		var/accepted = A.step_value("a5")
		if(accepted != "Yes")
			to_chat(user, span_vwarning("[belly_owner] refused the transfer!!"))
			return TRUE
		if(!belly_owner || !(belly_owner in exterior_range(1, host())))
			return TRUE
		to_chat(target,span_vwarning("You're squished from [host()]'s [lowertext(vore_selected_of(host()).name)] to [belly_owner]'s [lowertext(choice.name)]!"))
		to_chat(belly_owner,span_vwarning("[target] is squished from [host()]'s [lowertext(vore_selected_of(host()).name)] to your [lowertext(choice.name)]!"))
		vore_selected_of(host()).transfer_contents(target, choice)
	else
		to_chat(target,span_vwarning("You're squished from [host()]'s [lowertext(vore_selected_of(host()).name)] to their [lowertext(choice.name)]!"))
		vore_selected_of(host()).transfer_contents(target, choice)
	return TRUE

/// "Transform": Open the appearance changer on a human prey.
/datum/vore_look/proc/pick_transform(mob/user, atom/movable/target, params /*: record(pickall=num, intent=text, val=/obj/belly, pick=/atom/movable, option=text, targetBelly=/obj/belly) */) as num
	if(host().stat)
		to_chat(user,span_warning("You can't do that in your state!"))
		return TRUE

	if(!istype(target, /mob/living/carbon/human))
		return FALSE
	var/mob/living/carbon/human/H = target

	if(!pref_allowed(H, user, PREF_TRANSFORM))
		to_chat(user,span_warning("Your target can't be transformed!"))
		return FALSE

	var/datum/tgui_module/appearance_changer/vore/V = new(host(), H)
	V.tgui_interact(user)
	return TRUE

/// "Reform": Reform a ghost or MMI prey into its backed-up body. The prey is asked by a request (a ghost is not conscious, which an op's question to a third party requires).
/datum/vore_look/proc/pick_reform(mob/user, atom/movable/target, params /*: record(pickall=num, intent=text, val=/obj/belly, pick=/atom/movable, option=text, targetBelly=/obj/belly) */) as num
	if(host().stat)
		to_chat(user,span_warning("You can't do that in your state!"))
		return TRUE

	if(isobserver(target))
		reform_ghost_prey(user, target, params)
	else if(istype(target, /obj/item/mmi))
		reform_mmi_prey(user, target, params)
	return TRUE

/// Reform a ghost prey into its body backup, inside the selected belly.
/datum/vore_look/proc/reform_ghost_prey(mob/user, mob/observer/target, params /*: record(pickall=num, intent=text, val=/obj/belly, pick=/atom/movable, option=text, targetBelly=/obj/belly) */, accepted) as num
	var/mob/observer/T = target
	if(!ismob(T.body_backup) || GLOB.prevent_respawns.Find(T.mind.name) || ispAI(T.body_backup))
		to_chat(user,span_warning("They don't seem to be reformable!"))
		return TRUE

	if(isnull(accepted))
		open_request(src, /datum/prompt/choice, PROC_REF(reform_ghost_answered), answerer = T, asker = user, question = "[host()] is trying to reform your body! Would you like to get reformed inside [host()]'s [lowertext(vore_selected_of(host()).name)]?", title = "Reforming Attempt", choices = list("Yes", "No"), buttons = TRUE, timeout = 0)
		return TRUE
	if(accepted != "Yes")
		to_chat(user,span_warning("[T] refused to be reformed!"))
		return TRUE
	if(!isbelly(T.loc))
		to_chat(user,span_warning("[T] is no longer inside to be reformed!"))
		to_chat(T,span_warning("You can't be reformed outside of a belly!"))
		return TRUE

	if(isliving(T.body_backup))
		var/mob/living/body_backup = T.body_backup
		if(ishuman(body_backup))
			var/mob/living/carbon/human/H = body_backup
			H.reform_restore("reformed in [host()]", host())
		else
			body_backup.revive()
		body_backup.forceMove(T.loc)
		release(body_backup, STAT_SUSPENDED, body_backup)
		STATE_SET(body_backup, mob_misc, ajourn, 0)
		transfer_mind(T.mind, body_backup, "reformed in [host()]", force = TRUE)
		STATE_REF_SET(body_backup, mob_misc, teleop, null)
		rel_take(T, nameof(T.body_backup))
		vore_selected_of(host()).release_specific_contents(T, TRUE)
		if(istype(body_backup, /mob/living/simple_mob))
			var/mob/living/simple_mob/sm = body_backup
			if(sm.icon_rest && sm.resting)
				sm.set_icon_state(sm.icon_rest)
			else
				sm.set_icon_state(sm.icon_living)
		announce_ghost_joinleave(T.mind, 0, "They now occupy their body again.")

/// The ghost prey answered the reforming offer: the reform goes on with the answer.
/datum/vore_look/proc/reform_ghost_answered(datum/act/request/A) as null
	var/mob/user = A.request.asker
	var/mob/observer/T = A.request.answerer
	if(!A.answer || QDELETED(user) || QDELETED(T))
		return
	if(host().stat || !(T in vore_selected_of(host())))
		return // the pick is gone: the panel shows it
	reform_ghost_prey(user, T, null, A.answer.value)

/// Reform an MMI prey: its body backup is revived around it.
/datum/vore_look/proc/reform_mmi_prey(mob/user, obj/item/mmi/target, params /*: record(pickall=num, intent=text, val=/obj/belly, pick=/atom/movable, option=text, targetBelly=/obj/belly) */, accepted) as num
	var/obj/item/mmi/MMI = target
	var/mob/living/carbon/brain/mmi_occupant = MMI.get_occupant()
	var/datum/mind_host/mmi_host = get_mind_host(MMI)
	if(!ismob(MMI.body_backup) || !mmi_occupant?.mind || GLOB.prevent_respawns.Find(mmi_occupant.mind.name))
		to_chat(user,span_warning("They don't seem to be reformable!"))
		return TRUE
	if(isnull(accepted))
		open_request(src, /datum/prompt/choice, PROC_REF(reform_mmi_answered), answerer = mmi_occupant, asker = user, subject = MMI, question = "[host()] is trying to reform your body! Would you like to get reformed inside [host()]'s [lowertext(vore_selected_of(host()).name)]?", title = "Reforming Attempt", choices = list("Yes", "No"), buttons = TRUE, timeout = 0)
		return TRUE
	if(accepted != "Yes")
		to_chat(user,span_warning("[MMI] refused to be reformed!"))
		return TRUE

	if(isliving(MMI.body_backup))
		var/mob/living/body_backup = MMI.body_backup
		release(body_backup, STAT_SUSPENDED, body_backup)
		body_backup.forceMove(MMI.loc)
		STATE_SET(body_backup, mob_misc, ajourn, 0)
		STATE_REF_SET(body_backup, mob_misc, teleop, null)
		//And now installing the MMI into the body...
		if(isrobot(body_backup)) //Just do the reverse of getting the MMI pulled out in /obj/belly/proc/digestion_death
			var/mob/living/silicon/robot/R = body_backup
			R.revive()
			mmi_host.release_mind(R, "reformed by [key_name(user)]")
			move_into(R, nameof(R.mmi), MMI)
			R.add_language(LANGUAGE_ROBOT_TALK)
		else // the same install as the surgery step (install_mmi_holder())
			install_mmi_holder(body_backup, MMI)

			mmi_host.release_mind(body_backup, "reformed by [key_name(user)]")
			//You've hopefully already named yourself, so... not implementing that bit.
			var/mob/living/carbon/human/H = body_backup
			H.reform_restore("reformed around [MMI] in [host()]", host())
		rel_take(MMI, nameof(MMI.body_backup))

/// The MMI's occupant answered the reforming offer: the reform goes on with the answer.
/datum/vore_look/proc/reform_mmi_answered(datum/act/request/A) as null
	var/mob/user = A.request.asker
	var/obj/item/mmi/MMI = A.request.subject
	if(!A.answer || QDELETED(user) || QDELETED(MMI))
		return
	if(host().stat || !(MMI in vore_selected_of(host())))
		return // the pick is gone: the panel shows it
	reform_mmi_prey(user, MMI, null, A.answer.value)

/// "Health": Report the prey's vitality.
/datum/vore_look/proc/pick_health(mob/user, atom/movable/target, params /*: record(pickall=num, intent=text, val=/obj/belly, pick=/atom/movable, option=text, targetBelly=/obj/belly) */) as num
	var/mob/living/ourtarget = target
	to_chat(user, span_notice("Current health reading for \The [ourtarget]: [round(ourtarget.vitality() * 100)]%"))
	return TRUE

/// "Process": Instantly digest, absorb, break or knock out a consenting prey.
/datum/vore_look/proc/pick_process(datum/act/op/A, mob/user, atom/movable/target, params /*: record(pickall=num, intent=text, val=/obj/belly, pick=/atom/movable, option=text, targetBelly=/obj/belly) */) as num
	var/mob/living/ourtarget = target
	var/list/process_options /*: list(text) */ = process_options_of(ourtarget)

	if(!process_options.len)
		to_chat(user, span_vwarning("You cannot instantly process [ourtarget]."))
		return FALSE

	var/ourchoice = A.step_value("a8")
	if(!ourchoice)
		return FALSE
	if(!ourtarget.client)
		to_chat(user, span_vwarning("You cannot instantly process [ourtarget]."))
		return FALSE
	var/obj/belly/b = ourtarget.loc
	if(!istype(b) || b.owner != user)
		to_chat(user, span_vwarning("[ourtarget] isn't in your belly."))
		return FALSE
	switch(ourchoice)
		if("Digest")
			return b.instant_digest(user, ourtarget)
		if("Break Bone")
			return b.instant_break_bone(user, ourtarget)
		if("Absorb")
			return b.instant_absorb(user, ourtarget)
		if("Knockout")
			return b.instant_knockout(user, ourtarget)
		if("Cancel")
			return FALSE

/// "Health Check": Report the prey's vitality and what its state keeps it from doing.
/datum/vore_look/proc/pick_health_check(mob/user, atom/movable/target, params /*: record(pickall=num, intent=text, val=/obj/belly, pick=/atom/movable, option=text, targetBelly=/obj/belly) */) as num
	var/mob/living/carbon/human/H = target
	var/target_health = round(H.vitality() * 100)
	var/condition
	var/condition_consequences
	to_chat(user, span_vwarning("\The [target] is at [target_health]% health."))
	if(H.blinded)
		condition += "blinded"
		condition_consequences += "hear emotes"
	if(H.has_status(STAT_PARALYZED))
		if(condition)
			condition += " and "
			condition_consequences += " or "
		condition += "paralysed"
		condition_consequences += "make emotes"
	if(H.has_status(STAT_SLEEPING))
		if(condition)
			condition += " and "
			condition_consequences += " or "
		condition += "sleeping"
		condition_consequences += "hear or do anything"
	if(condition)
		to_chat(user, span_vwarning("\The [target] is currently [condition], they will not be able to [condition_consequences]."))
	return FALSE

/datum/vore_look/proc/perform_prey_ability(datum/act/op/A, belly /*: /obj/belly */, ability_arg) as num
	var/mob/user = A.actor
	if(isnull(belly))
		return FALSE
	if(!isliving(user))
		return FALSE
	var/obj/belly/OB = belly

	if(!(user in OB))
		return TRUE // Aren't here anymore, need to update menu

	var/ability = ability_arg
	if(!(ability in list("devour_as_absorbed")))
		return FALSE

	switch(ability)
		if("devour_as_absorbed")
			if(!(OB.mode_flags & DM_FLAG_ABSORBEDVORE))
				return FALSE
			var/mob/living/living_user = user
			living_user.absorb_devour()

	return TRUE

/datum/vore_look/proc/set_spont_belly(datum/act/op/A, attribute as text, val as text) as num
	switch(attribute)
		if("rear")
			var/spont_target = html_encode(val)
			// "Current Selected" clears the field; STATE_SET drops the lazy state once its last field is back at the default.
			STATE_SET(host(), spont_belly, spont_belly_rear, spont_target == "Current Selected" ? null : spont_target)
			set_unsaved_changes(TRUE)
			return TRUE
		if("front")
			var/spont_target = html_encode(val)
			// "Current Selected" clears the field; STATE_SET drops the lazy state once its last field is back at the default.
			STATE_SET(host(), spont_belly, spont_belly_front, spont_target == "Current Selected" ? null : spont_target)
			set_unsaved_changes(TRUE)
			return TRUE
		if("left")
			var/spont_target = html_encode(val)
			// "Current Selected" clears the field; STATE_SET drops the lazy state once its last field is back at the default.
			STATE_SET(host(), spont_belly, spont_belly_left, spont_target == "Current Selected" ? null : spont_target)
			set_unsaved_changes(TRUE)
			return TRUE
		if("right")
			var/spont_target = html_encode(val)
			// "Current Selected" clears the field; STATE_SET drops the lazy state once its last field is back at the default.
			STATE_SET(host(), spont_belly, spont_belly_right, spont_target == "Current Selected" ? null : spont_target)
			set_unsaved_changes(TRUE)
			return TRUE
	return FALSE

/datum/vore_look/proc/sanitize_fixed_list(list/messages, type as text, delim = "\n\n" as text, limit as num) as null
	if(!limit)
		CRASH("[type] set message called without limit!")
	VPPREF_MESSAGE_SANITY(type)

	if(!islist(messages) || LAZYLEN(messages) != 10)
		CRASH("[type] set message lists with invalid length!")

	for(var/i = 1, i <= messages.len, i++)
		messages[i] = sanitize(messages[i], limit, FALSE, TRUE, FALSE) || ""

	switch(type)
		if(GENERAL_EXAMINE_NUTRI)
			host().vore_prefs.nutrition_messages = messages
		if(GENERAL_EXAMINE_WEIGHT)
			host().vore_prefs.weight_messages = messages

/// The original act_ask answer re-enters the current interactive UI's typed row.
/datum/prompt/choice/vore_reload_preferences
	timeout = 0

/datum/prompt/choice/vore_load_preferences
	parent_type = /datum/prompt/choice/vore_reload_preferences

/datum/vore_look/proc/vore_reload_preferences_apply(mob/user) as num
	if(!host().apply_vore_prefs())
		tgui_alert_async(user, "ERROR: " + STATION_PREF_NAME + "-specific preferences failed to apply!","Error")
	else
		to_chat(user,span_notice(STATION_PREF_NAME + "-specific preferences applied from active slot!"))
		set_unsaved_changes(FALSE)
	return TRUE

/datum/vore_look/proc/vore_load_preferences_apply() as num
	// The slot is picked next; picking it applies the preferences.
	host().load_vore_prefs_from_slot()
	set_unsaved_changes(TRUE)
	return TRUE

/// Continue the original save row with scalar answers while rereading current warning conditions.
/datum/prompt/choice/vore_save_preferences
	timeout = 0
	recheck_on_open = TRUE
	/// The panel whose bellies are saved (the window that asks may be another holder's: vore_panel_question_refusal()).
	var/datum/vore_look/panel

CAPABILITIES(/datum/prompt/choice/vore_save_preferences)
	ref_one(nameof(panel), /datum/vore_look)

/datum/prompt/choice/vore_save_preferences/recheck_extra()
	. = vore_panel_question_refusal(src, panel)
	if(.)
		return
	var/datum/tgui/original_ui = owner
	if(original_ui.status != STATUS_INTERACTIVE)
		return "not interactive"
	return null

/datum/tgui/proc/vore_save_preferences_answered(datum/act/request/A) as null
	if(!A.answer)
		return
	var/list/answers = A.request.captured.Copy()
	answers[A.request.step_name] = A.answer.value
	var/datum/prompt/choice/vore_save_preferences/asked = A.request
	asked.panel?.vore_save_preferences_step(src, answers)

/datum/vore_look/proc/vore_save_preferences_step(datum/tgui/ui, list/answers) as num
	if(isnewplayer(host()))
		var/choice = answers["a1"]
		if(isnull(choice))
			open_request(ui, /datum/prompt/choice/vore_save_preferences, TYPE_PROC_REF(/datum/tgui, vore_save_preferences_answered), answerer = ui.user, panel = src, step_name = "a1", captured = answers.Copy(), question = "Warning: Saving your vore panel while in the lobby will save it to the CURRENTLY LOADED character slot, and potentially overwrite it. Are you SURE you want to overwrite your current slot with these vore bellies?", title = "WARNING!", choices = list("No, abort!", "Yes, save."), buttons = TRUE)
		if(isnull(choice))
			return
		if(choice != "Yes, save.")
			return TRUE
	else if(host().real_name != host().client.prefs.read_preference(/datum/preference/name/real_name) || (!ishuman(host()) && !issilicon(host())))
		var/choice = answers["a2"]
		if(isnull(choice))
			open_request(ui, /datum/prompt/choice/vore_save_preferences, TYPE_PROC_REF(/datum/tgui, vore_save_preferences_answered), answerer = ui.user, panel = src, step_name = "a2", captured = answers.Copy(), question = "Warning: Saving your vore panel while playing what is very-likely not your normal character will overwrite whatever character you have loaded in character setup. Maybe this is your 'playing a simple mob' slot, though. Are you SURE you want to overwrite your current slot with these vore bellies?", title = "WARNING!", choices = list("No, abort!", "Yes, save."), buttons = TRUE)
		if(isnull(choice))
			return
		if(choice != "Yes, save.")
			return TRUE
	// Lets check for unsavable bellies...
	var/list/unsavable_bellies /*: list(text) */ = list()
	for(var/obj/belly/B in host().vore_organs)
		if(B.prevent_saving)
			unsavable_bellies += B.name
	if(LAZYLEN(unsavable_bellies))
		var/choice = answers["a3"]
		if(isnull(choice))
			open_request(ui, /datum/prompt/choice/vore_save_preferences, TYPE_PROC_REF(/datum/tgui, vore_save_preferences_answered), answerer = ui.user, panel = src, step_name = "a3", captured = answers.Copy(), question = "Warning: One or more of your vore organs are unsavable. Saving now will save every vore belly except \[[jointext(unsavable_bellies, ", ")]\]. Are you sure you want to save?", title = "WARNING!", choices = list("No, abort!", "Yes, save."), buttons = TRUE)
		if(isnull(choice))
			return
		if(choice != "Yes, save.")
			return TRUE
	if(!host().save_vore_prefs())
		tgui_alert_async(ui.user, "ERROR: " + STATION_PREF_NAME + "-specific preferences failed to save!","Error")
	else
		to_chat(ui.user, span_notice(STATION_PREF_NAME + "-specific preferences saved!"))
		set_unsaved_changes(FALSE)
	return TRUE

#undef STATION_PREF_NAME
#undef VORE_BELLY_TAB
#undef VORE_INSIDE_TAB
#undef SOULCATCHER_TAB
#undef GENERAL_TAB
#undef VORE_CONTENTS_SUBTAB


/// Note, we do this in case we ever want to allow people to view others vore panels (a relation view: null once it is deleted).
/datum/vore_look/proc/host() as /mob
	return host
