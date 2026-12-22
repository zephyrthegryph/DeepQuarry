// savefile is single-version on this fork. No legacy migrations carried over.

/datum/preferences/proc/save_data_needs_update(list/save_data /*: list(text = json) */) as num
	// null OR empty tree = fresh savefile / new char; anything else with the current
	// version = fine; anything else = stale, wipe it.
	// A brand-new /datum/json_savefile has a non-null but EMPTY tree, and an empty list is
	// truthy in DM — the old `!save_data` test fell through to -2 and every first-time
	// player got the "incompatible upstream version" warning + a pointless backup.
	if(!islist(save_data) || !length(save_data))
		return -1
	if(save_data["version"] == SAVEFILE_VERSION_MAX)
		return -1
	return -2

/datum/preferences/proc/update_preferences(current_version as num, datum/json_savefile/S) as null
	return // no migrations on this fork.

/datum/preferences/proc/update_character(current_version as num, list/save_data /*: list(text = json) */) as null
	return // no migrations on this fork.

/datum/preferences/proc/load_path(ckey as text, filename = "preferences.json" as text) as null
	if(!ckey || !load_and_save)
		return
	path = "data/player_saves/[copytext(ckey,1,2)]/[ckey]/[filename]"

/datum/preferences/proc/load_savefile() as null
	if(load_and_save && !path)
		CRASH("Attempted to load savefile without first loading a path!")
	rel_set(src, nameof(savefile), new /datum/json_savefile(load_and_save ? path : null))

// General preferences, have to be preloaded
/datum/preferences/proc/load_early_prefs() as null
	lastchangelog	= text_or_null(savefile.get_entry("lastchangelog", lastchangelog))
	set_default_slot(num_or_null(savefile.get_entry("default_slot", default_slot)))
	lastnews		= text_or_null(savefile.get_entry("lastnews", lastnews))
	lastlorenews	= text_or_null(savefile.get_entry("lastlorenews", lastlorenews))
	var/list/saved_bindings = savefile.get_entry("key_bindings", key_bindings)
	key_bindings = saved_bindings
	right_click_binding	= text_or_null(savefile.get_entry("right_click_binding", right_click_binding))

/datum/preferences/proc/sanitize_early_prefs() as null
	lastchangelog	= sanitize_text(lastchangelog, initial(lastchangelog))
	set_default_slot(sanitize_integer(default_slot, 1, CONFIG_GET(number/character_slots), initial(default_slot)))
	lastnews		= sanitize_text(lastnews, initial(lastnews))
	lastlorenews	= sanitize_text(lastlorenews, initial(lastlorenews))
	key_bindings	= sanitize_keybinding_overrides(key_bindings)
	// A binding no longer offered goes back to the default: a savefile from before the right-click popup's removal (2026-12) holds its "menu" choice,
	// which is "nothing" now (containers still open on a right click; the popup's actions are the Inspect tab's). Written back on the next save.
	if(!isnull(right_click_binding) && !(right_click_binding in RIGHT_CLICK_BINDINGS))
		log_input("Preferences: [client_ckey || "an unknown player"]'s right-click binding \"[right_click_binding]\" is no longer offered; it is now \"[initial(right_click_binding)]\".")
	right_click_binding	= text_or_null(sanitize_inlist(right_click_binding, RIGHT_CLICK_BINDINGS, initial(right_click_binding)))

/datum/preferences/proc/save_early_prefs() as null
	savefile.set_entry("lastchangelog",	lastchangelog)
	savefile.set_entry("default_slot",	default_slot)
	savefile.set_entry("lastnews",		lastnews)
	savefile.set_entry("lastlorenews",	lastlorenews)
	savefile.set_entry("key_bindings",	key_bindings)
	savefile.set_entry("right_click_binding",	right_click_binding)

/datum/preferences/proc/load_preferences(skip_client as num) as num
	if(!savefile)
		stack_trace("Attempted to load the preferences of [client()] without a savefile; did you forget to call load_savefile?")
		load_savefile()
		if(!savefile)
			stack_trace("Failed to load the savefile for [client()] after manually calling load_savefile; something is very wrong.")
			return FALSE

	var/needs_update = save_data_needs_update(savefile.get_object())
	if(load_and_save && (needs_update <= -2)) //fatal, can't load any data
		var/bacpath = "[path].updatebac" //todo: if the savefile version is higher then the server, check the backup, and give the player a prompt to load the backup
		if(fexists(bacpath))
			fdel(bacpath) //only keep 1 version of backup
		fcopy(savefile.path, bacpath) //byond helpfully lets you use a savefile for the first arg.
		// surface the wipe so the player knows their old savefile was incompatible
		// with the fork's clean-room pref schema. Backup is preserved at <path>.updatebac
		// for manual recovery / admin help.
		if(client())
			to_chat(client(), span_warning("Your savefile is from an incompatible upstream version and could not be loaded. A backup was saved to your data directory; please re-create your characters. If you believe this is an error, contact server staff."))
		return FALSE

	drop_retired_player_keys(savefile.get_object())

	if(!skip_client)
		apply_all_client_preferences()

	load_early_prefs()
	sanitize_early_prefs()

	//try to fix any outdated data if necessary
	if(needs_update >= 0)
		var/bacpath = "[path].updatebac" //todo: if the savefile version is higher then the server, check the backup, and give the player a prompt to load the backup
		if(fexists(bacpath))
			fdel(bacpath) //only keep 1 version of backup
		fcopy(savefile.path, bacpath) //byond helpfully lets you use a savefile for the first arg.
		update_preferences(needs_update, savefile) //needs_update = savefile_version if we need an update (positive integer)

		// Bay player_setup.load_preferences chain deleted; PREFERENCE_PLAYER prefs
		// load via the per-pref read() path triggered by read_preference() in apply_all_client_preferences().

		//save the updated version
		var/old_default_slot = default_slot

		for(var/slot in savefile.get_object()) //but first, update all current character slots.
			if (copytext(slot, 1, 10) != "character")
				continue
			var/slotnum = text2num(copytext(slot, 10))
			if (!slotnum)
				continue
			// max_save_slots = max(max_save_slots, slotnum) //so we can still update byond member slots after they lose memeber status
			set_default_slot(slotnum)
			if(load_character())
				save_character()
		set_default_slot(old_default_slot)
		save_preferences()
	// Bay player_setup.load_preferences chain deleted; see comment above.

	return TRUE

/datum/preferences/proc/save_preferences(background = FALSE as num) as num
	if(!savefile)
		CRASH("Attempted to save the preferences of [client()] without a savefile. This should have been handled by load_preferences()")
	savefile.set_entry("version", SAVEFILE_VERSION_MAX) //updates (or failing that the sanity checks) will ensure data is not invalid at load. Assume up-to-date

	// Bay player_setup.save_preferences chain deleted; per-pref write() handles persistence.

	for(var/preference_type in GLOB.preference_entries)
		var/datum/preference/preference = GLOB.preference_entries[preference_type]
		if(preference.savefile_identifier != PREFERENCE_PLAYER)
			continue

		if(!(preference.type in recently_updated_keys))
			continue

		LAZYREMOVE(recently_updated_keys, preference.type)

		if(preference_type in value_cache)
			write_preference(preference, preference.pref_serialize(LAZYACCESS(value_cache, preference_type)))

	save_early_prefs()
	return savefile.save(background)

/datum/preferences/proc/reset_slot() as num
	var/bacpath = "[path].resetbac"
	if(fexists(bacpath))
		fdel(bacpath) //only keep 1 version of backup
	fcopy(savefile.path, bacpath) //byond helpfully lets you use a savefile for the first arg.

	savefile.remove_entry("character[default_slot]")
	set_default_slot(1)

	clear_character_previews()

	// Load slot 1 character
	load_character()
	// And save them immediately, in case we load an empty slot
	save_character()
	save_preferences()
	return TRUE

/datum/preferences/proc/load_character(slot as num) as num
	SHOULD_NOT_SLEEP(TRUE)
	if(!slot)
		slot = default_slot

	slot = sanitize_integer(slot, 1, CONFIG_GET(number/character_slots), initial(default_slot))
	if(preview_slot_data)
		return FALSE
	var/list/save_data = savefile.get_object("character[slot]") // This is allowed to be null and will give a -1 in needs_update

	if(savefile.load_failed)
		return FALSE
	var/needs_update = save_data_needs_update(save_data)
	if(needs_update == -2) //fatal, can't load any data
		return FALSE
	// Keep both the active cache and its write destination on the old slot if validation fails.
	if(slot != default_slot)
		set_default_slot(slot)
		savefile.set_entry("default_slot", slot)

	var/palette_new_character = !length(save_data)
	// The read loop below writes a default for a missing body_stores; whether the slot had one is asked before it.
	var/needs_body_stores = !palette_new_character && isnull(save_data["body_stores"])
	migrate_retired_character_keys(save_data)
	// Read everything into cache (pre-migrations, as migrations should have access to deserialized data)
	// Uses priority order as some values may rely on others for creating default values
	for(var/datum/preference/preference as anything in get_preferences_in_priority_order())
		if(preference.savefile_identifier != PREFERENCE_CHARACTER)
			continue

		remove_value_cache(preference.type)
		read_preference(preference.type)

	link_palette_on_load(palette_new_character)
	migrate_limb_colors()
	link_skin_and_eyes()
	migrate_robotic_parts()
	if(needs_body_stores)
		migrate_body_stores()

	// Bay player_setup.load_character chain deleted; pre-cache loop above already
	// loaded every PREFERENCE_CHARACTER pref from save_data via read_preference().

	//try to fix any outdated data if necessary
	//preference updating will handle saving the updated data for us.
	if(needs_update >= 0 || needs_update == -3)
		update_character(needs_update, save_data) //needs_update == savefile_version if we need an update (positive integer

	clear_character_previews()
	invalidate_all_catalogs()
	return TRUE

/datum/preferences/proc/save_character(override as num) as num
	SHOULD_NOT_SLEEP(TRUE)
	if(!savefile)
		return FALSE

	var/tree_key = "character[default_slot]"
	var/first_save = FALSE
	if(!(tree_key in savefile.get_object()))
		savefile.set_entry(tree_key, list())
		first_save = TRUE
	var/save_data = preview_slot_data || savefile.get_object(tree_key)
	if(!save_data || savefile.load_failed)
		return FALSE

	for(var/datum/preference/preference as anything in get_preferences_in_priority_order())
		if(preference.savefile_identifier != PREFERENCE_CHARACTER && !first_save && !override)
			continue

		if(!(preference.type in recently_updated_keys) && !first_save && !override)
			continue

		LAZYREMOVE(recently_updated_keys, preference.type)

		if(preference.type in value_cache)
			write_preference(preference, preference.pref_serialize(LAZYACCESS(value_cache, preference.type)))

	save_data["version"] = SAVEFILE_VERSION_MAX //load_character will sanitize any bad data, so assume up-to-date.
	// Bay player_setup.save_character chain deleted; per-pref write() handles persistence.

	return TRUE

/datum/preferences/proc/overwrite_character(slot as num) as num
	if(!savefile)
		return FALSE
	if(!slot)
		slot = default_slot

	// This basically just changes default_slot without loading the correct data, so the next save call will overwrite
	// the slot
	slot = sanitize_integer(slot, 1, CONFIG_GET(number/character_slots), initial(default_slot))
	if(preview_slot_data)
		return FALSE
	if(slot != default_slot)
		set_default_slot(slot)
		// Don't copy NIF to the new slot; clear migrated /datum/preference values.
		update_preference_by_type(/datum/preference/nif_path, null)
		update_preference_by_type(/datum/preference/numeric/nif_durability, null)
		update_preference_by_type(/datum/preference/nif_savedata, list())
		savefile.set_entry("default_slot", slot)

	// Clear stale data before overwriting.
	savefile.remove_entry("character[slot]")

	return TRUE

/datum/preferences/proc/sanitize_preferences() as num
	// walk the /datum/preference registry and run each entry's sanitize() against
	// its currently-cached value. Per-pref sanitizers live in _pref_sanitizers.dm.
	// Cross-pref invariants are enforced by /datum/preference_constraint subtypes after
	// each update; this proc just makes sure the load-time values are clean.
	//
	// Sanitizers commonly mutate list values in place and return the same reference, so
	// `sanitized != current` would be a same-ref comparison → always FALSE → the cleanup
	// would silently drop. For list values we compare their encoded form from before and after the
	// sanitizer, so stale data leaves the savefile while a clean list costs no write: every write of
	// a character pref redraws the preview (copy_to runs this on every spawn: about 7 redraws a join).
	begin_update_batch()
	for(var/pref_type in GLOB.preference_entries)
		var/datum/preference/pref = GLOB.preference_entries[pref_type]
		if(pref.savefile_identifier != PREFERENCE_CHARACTER)
			continue
		var/current = read_preference_raw(pref_type) // the stored form: a palette link is not a stale value
		// A sanitizer that cleans a list in place leaves `current` the same reference as `sanitized`, so compare what the list held before with what it holds now.
		var/before = islist(current) ? json_encode(current) : null
		var/sanitized = pref.sanitize(current, src)
		if(islist(sanitized) ? json_encode(sanitized) != before : sanitized != current)
			update_preference_by_type(pref_type, sanitized)
	end_update_batch()
	return TRUE


/// Account settings that were deleted (doc/rewrite/proposals/settings_audit.md). A save that still holds one drops it on load.
GLOBAL_LIST_INIT(retired_player_pref_keys, list( //: list(text)
	// The chat settings: the default serves (admin attack logs off; prayers, radio, remote LOOC and deadchat on; OOC colour unset).
	"CHAT_ATTACKLOGS",
	"CHAT_PRAYER",
	"CHAT_RADIO",
	"CHAT_RLOOC",
	"CHAT_ADSAY",
	"ooccolor",
	"CHAT_DEBUGLOGS", // no reader
	"vvdark", // no reader
	"vvgfi", // no reader
	"NEWS_POPUP", // no reader; the lore news popup is gone
	"HUD_HOTKEYS", // no reader
	"SHOW_PROGRESS", // no reader; progress bars always show
	"SOUND_INSTRUMENT", // no reader; the Instruments volume (sound_instruments) is the setting
	"BROWSER_STYLED", // no reader
	// The second audit (doc/rewrite/proposals/settings_audit.md): the default serves almost everyone, or a volume channel replaced it.
	"ATTACK_ICONS",
	"AUTO_AFK",
	"AutoPunctuation",
	"BELCH_NOISES",
	"BLOOP_SOUNDS",
	"BellyEntranceLogs",
	"CHAT_GHOSTRADIO",
	"CHAT_GHOSTSIGHT",
	"CHAT_INLINE_INPUT",
	"CHAT_SHOWICONS",
	"DIGEST_NOISES",
	"EATING_NOISES",
	"EMOTE_NOISES",
	"EMOTE_SOUNDS",
	"EMOTE_VARY",
	"GHOST_SEE_WHISUBTLE",
	"HardsuitActivation",
	"HotkeyButtons",
	"INV_TOOLTIPS",
	"LiquidbellyVisuals",
	"MOB_TOOLTIPS",
	"MULTI_LANGUAGE_YAP_MODE",
	"MessengerEmbeds",
	"PAIN_FREQUENCY",
	"PRECISE_PLACEMENT",
	"RADIO_SOUNDS",
	"RECEIVE_TIPS",
	"RUNECHAT_BALLOON_MESSAGES",
	"RUNECHAT_BORDER",
	"RUNECHAT_LONG",
	"RUNECHAT_OBJ",
	"SAFE_FIRING",
	"SAY_SOUNDS",
	"SHOW_STATUS",
	"SHOW_TYPING_SUBTLE",
	"SLEEP_MUSIC",
	"SOUND_AIRPUMP",
	"SOUND_ALARMLOOP",
	"SOUND_AMBIENCE",
	"SOUND_DEPARTMENTDOORS",
	"SOUND_DROPPED",
	"SOUND_FRIDGEHUM",
	"SOUND_JUKEBOX",
	"SOUND_OLDDOORS",
	"SOUND_PICKED",
	"SOUND_SUPERMATTER",
	"SOUND_WEATHER",
	"SUBTLE_SOUNDS",
	"ShowNutrition",
	"TGUI_SAY",
	"TGUI_SAY_LIGHT_MODE",
	"TGUI_SAY_PREVIEW",
	"ui_scale",
	"UI_style",
	"UI_style_alpha",
	"UI_style_color",
	"VCHAT_ENABLE",
	"VORE_HEALTH_BARS",
	"WHISPER_SOUNDS",
	"ambience_chance",
	"ambience_freq",
	"auto_fit_viewport",
	"obfuscate_job",
	"obfuscate_key",
	"tgui_fancy",
	"tgui_input_mode",
	"tgui_large_buttons",
	"tgui_lock",
	"tgui_say_emotes",
	"tgui_say_height",
	"tgui_say_width",
	"tgui_swapped_buttons",
	"tooltipstyle",
	// The Game Options cleanup: always on, always off or fixed to the default.
	"AMBIENT_OCCLUSION_PREF", // ambient occlusion is gone
	"AUTOTRANSCORE", // the transcore is always notified
	"CHAT_DEAD", // deadchat is always shown
	"CHAT_GHOSTEARS", // ghosts always hear everything
	"CHAT_LOOC", // LOOC is always shown
	"CHAT_MENTION", // name mentions are always emphasized
	"CHAT_OOC", // OOC is always shown
	"EXAMINE_IN_CHAT", // examining always opens the Inspect panel
	"EXAMINE_MODE", // examining is always the verbose block
	"RUNECHAT_MOB", // runechat is always on
	"SHOW_TYPING", // the typing indicator is always shown
	"WHISUBTLE_VIS", // ghosts never see whispers and subtles
	"ignored_players", // the ignore list is gone
))

/// Character settings that were deleted. A slot that still holds one drops it on load.
GLOBAL_LIST_INIT(retired_character_pref_keys, list( //: list(text)
	"synth_markings", // markings always draw on robotic limbs
	"Private_Notes", // private notes are gone
	"vantag_volunteer", // no reader; vantag_preference is the setting
	"equip_preview_mob", // the preview always wears the loadout and job outfit
	// The second audit cut these: the default serves almost everyone, or the field duplicated another.
	"antag_faction",
	"antag_vis",
	"bday_announce",
	"communicator_visibility",
	"custom_link",
	"exploit_record",
	"name_is_always_random",
	"ttone",
	"uplinklocation",
	// The character setup cleanup cut these: nothing is carried between rounds, eggs are the species' own, and there are no custom weather messages.
	"persistence_settings",
	"vore_egg_type",
	"custom_heat",
	"custom_cold",
))

/// A per-sound toggle that was switched off mutes the volume channel that replaced it.
GLOBAL_LIST_INIT(retired_sound_toggle_channels, list( //: list(text = null|text)
	"BELCH_NOISES" = VOLUME_CHANNEL_VORE,
	"BLOOP_SOUNDS" = VOLUME_CHANNEL_VOICE,
	"DIGEST_NOISES" = VOLUME_CHANNEL_VORE,
	"EATING_NOISES" = VOLUME_CHANNEL_VORE,
	"EMOTE_NOISES" = VOLUME_CHANNEL_VOICE,
	"EMOTE_SOUNDS" = VOLUME_CHANNEL_VOICE,
	"RADIO_SOUNDS" = VOLUME_CHANNEL_VOICE,
	"SAY_SOUNDS" = VOLUME_CHANNEL_VOICE,
	"SOUND_AIRPUMP" = VOLUME_CHANNEL_MACHINERY_IDLE,
	"SOUND_ALARMLOOP" = VOLUME_CHANNEL_ALARMS,
	"SOUND_AMBIENCE" = VOLUME_CHANNEL_AMBIENCE,
	"SOUND_FRIDGEHUM" = VOLUME_CHANNEL_MACHINERY_IDLE,
	"SOUND_SUPERMATTER" = VOLUME_CHANNEL_MACHINERY,
	"SOUND_WEATHER" = VOLUME_CHANNEL_WEATHER,
	"SUBTLE_SOUNDS" = VOLUME_CHANNEL_VOICE,
	"WHISPER_SOUNDS" = VOLUME_CHANNEL_VOICE,
	"SOUND_JUKEBOX" = null, // media_volume
))

/datum/preferences/proc/drop_retired_player_keys(list/save_data /*: list(text = json) */) as null
	if(!islist(save_data))
		return
	for(var/key in GLOB.retired_sound_toggle_channels)
		if(isnull(save_data[key]) || text2num("[save_data[key]]"))
			continue
		var/channel = GLOB.retired_sound_toggle_channels[key]
		if(!channel)
			save_data["media_volume"] = 0
			continue
		var/list/volumes /*: json */ = save_data["volume_channels"]
		if(!islist(volumes))
			volumes = list()
			save_data["volume_channels"] = volumes
		volumes[channel] = 0
	save_data -= GLOB.retired_player_pref_keys

/// Drops every retired key from the slot.
/datum/preferences/proc/migrate_retired_character_keys(list/save_data /*: list(text = json) */) as null
	if(!islist(save_data))
		return
	save_data -= GLOB.retired_character_pref_keys
	migrate_glowing_eyes_trait(save_data)

/// The trait that made a character's eyes glow was removed: a slot that took it keeps the glow as the full emissive level of its eye colour.
/datum/preferences/proc/migrate_glowing_eyes_trait(list/save_data /*: list(text = json) */) as null
	var/list/traits /*: json */ = save_data["neu_traits"]
	if(!islist(traits))
		return
	var/static/retired_trait = "/datum/trait/neutral/glowing_eyes" // saved by name: the type is gone
	var/had_trait = FALSE
	for(var/entry in traits.Copy())
		if("[entry]" == retired_trait)
			traits -= entry
			had_trait = TRUE
	if(!had_trait)
		return
	var/list/levels /*: json */ = islist(save_data["color_glow"]) ? save_data["color_glow"] : list()
	levels["eyes_color"] = 100
	save_data["color_glow"] = levels
	log_world("PREFS: [client_ckey] had the Glowing Eyes trait; its eye colour now glows at 100%")
