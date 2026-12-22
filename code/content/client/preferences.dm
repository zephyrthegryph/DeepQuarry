GLOBAL_LIST_EMPTY(preferences_datums) //: list(text=/datum/preferences)

/datum/preferences
	/// The path to the general savefile for this datum
	var/path as text|null
	/// Whether or not we allow saving/loading. Used for guests, if they're enabled
	var/load_and_save = TRUE as num
	/// Ensures that we always load the last used save, QOL
	var/default_slot = 1 as num

	//non-preference stuff
	var/warns = 0 as num
	var/muted = 0 as num
	var/last_ip //: text|null
	var/last_id //: text|null
	COOLDOWN_DECLARE(saved_notification)
	/// Serialized character subtree isolated from player settings and disk writes.
	var/list/preview_slot_data //: list(text = json)

	//game-preferences
	var/lastchangelog = "" as text // Saved changlog filesize to detect if there was a change //

	// be_special, b_type, blood_reagents, headset, backbag, pdachoice, no_jacket,
	// h_style, grad_style, f_style, alternate_languages, language_prefixes,
	// language_custom_keys, gear_list, gear_slot, traits (legacy alias),
	// digitigrade, antag_faction, antag_vis all migrated to /datum/preference
	// subtypes. species_preview was unused; deleted.

		//Mob preview
	// replaced the BYOND map control approach entirely. Instead of
	// rendering the mannequin onto a map element via screen objects, we
	// flatten the mannequin (4 directions) and the BG into base-64 PNGs
	// via getFlatIcon + icon2base64 and ship them in tgui_data. React
	// displays them as scaled <img> tags. This sidesteps the unreliable
	// BYOND dynamic-map-element creation path (icon-size honoring race,
	// the "sometimes tiny" symptom) and gives us deterministic sizing.
	//
	// character_preview_b64 is an assoc list: "south"/"north"/"east"/"west"
	// → base-64 string for the mannequin facing that direction; "bg" → the
	// background icon's base-64 string. Rebuilt by update_character_previews
	// every time update_preview_icon runs (every pref change).
	var/list/character_preview_b64 //: list(text = text)

	//character preferences

	var/list/randomise //: list(text = num)

	// maps each organ to either null(intact), "cyborg" or "amputated"
	// will probably not be able to do this for head and torso ;)

	// body_markings, flavor_texts, flavour_texts_robot, custom_link, exploit_record migrated to /datum/preference subtypes.

	var/tmp/client/client
	var/client_ckey = null as text|null

	// communicator_visibility/ringtone migrated to /datum/preference subtypes.

	// Bay player_setup chain deleted; per-pref sanitize/save/load handles
	// everything. /datum/browser/panel also removed (tgui-migration replaces all
	// browse()/datum/browser usage).

	var/lastnews as text|null // Hash of last seen lobby news content.
	var/lastlorenews as text|null //ID of last seen lore news article.
	/// Keybinding overrides: profile -> (binding id -> list of keys). Null means all defaults.
	var/list/key_bindings //: list(text = list(text = list(text)))
	/// What a plain right click does on the map where nothing answers it itself (a container opens either way): INPUT_ACTION_NONE or INPUT_ACTION_ALTERNATE.
	var/right_click_binding = INPUT_ACTION_NONE as text


	///If they are currently in the process of swapping slots, don't let them open 999 windows for it and get confused
	var/selecting_slots = FALSE as num

	/// The json savefile for this datum
	var/datum/json_savefile/savefile

	// when non-zero, defers save flushes inside a transactional update_many() block.
	var/save_batch_depth = 0 as num
	/// Set when at least one save would have fired during the current batch.
	var/save_batch_dirty = FALSE as num
	/// Depth counter for nested constraint cascades. The runner refuses to recurse past
	/// PREF_CONSTRAINT_MAX_DEPTH so a constraint that triggers itself (directly or
	/// transitively through another constraint) crashes loudly instead of stack-bombing.
	var/constraint_cascade_depth = 0 as num
	/// Re-entry guard for update_preview_icon(). apply_hooks that write prefs as a side
	/// effect would otherwise re-trigger preview generation and infinite-recurse.
	var/updating_preview_icon = FALSE as num
	// / Guard for the deferred static_data push (full update — used
	/// when an editor cache entry was invalidated, e.g. species change drops
	/// loadout's catalog). Coalesces multiple invalidations in one tick.
	var/preview_pending = FALSE as num
	// / Guard for the deferred ui_data push (data-only update — used
	/// for routine pref edits, slider drags, etc. that only need to refresh
	/// the preview assets / pref values). Avoids the heavy reconciliation
	/// that send_full_update would trigger.
	var/data_push_pending = FALSE as num
	// / Cache of editor static_data payloads ({editor_key → list}).
	/// Built lazily by the character_setup middleware's get_ui_static_data.
	/// Invalidated by update_preference when a structural pref changes (see
	/// GLOB.editor_static_invalidator_keys). null means "not built yet".
	var/list/editor_static_cache = null //: list(text = list(json))
	/// Monotonic version per editor catalog. Each pooled browser window reports
	/// which version it has received so large catalogs are sent once per slot.
	var/list/editor_static_versions //: list(text = num)
	/// window id -> (editor key -> last delivered version)
	var/list/window_editor_versions //: list(text = text|list(text = num))
	/// Window ids that explicitly requested their active editor catalogs. Cold
	/// opens render the category shell first and request these on the next update.
	var/list/force_catalogs_by_window //: list(text = num)
	/// Cached static category structures, indexed by category name.
	var/list/category_static_cache //: list(text = list(json))
	/// Ordered category names matching category_static_cache.
	var/list/category_index //: list(text)
	/// Changes whenever play mode alters the visible category/group structure.
	var/category_structure_version = 1 as num
	/// window id -> last delivered category-structure version
	var/list/window_category_versions //: list(text = text|list(text = num))
	/// Category whose mutable editor state is currently being produced.
	var/open_category = "identity" as text
	/// Bumped whenever character_preview_b64 changes; the ~50 KB of base64 ships to a window only when its copy is older.
	var/preview_version = 1 as num
	/// New frames that have not gone out yet: every window's data carries them until the push to every open window ran (flush_data_push()).
	var/preview_unsent = TRUE as num
	/// Window ids that asked (once, after opening) for every tab's structure, values, editor data and catalogs,
	/// so later tab switches render from the client's cache at once.
	var/list/prefetch_by_window //: list(text = list(json))
	/// REALTIMEOFDAY captured immediately before opening Preferences.
	var/open_requested_at as num|null
	/// Most recent synchronous mannequin composition cost in milliseconds.
	var/last_preview_render_ms = 0 as num
	/// Bumped when anything an editor's data may read changes (a setting, an editor action, a slot load): note_editor_data_changed().
	var/editor_data_version = 1 as num
	/// Only populated inside the synchronous build_ui_data call. Keys are preference type paths.
	var/list/editor_read_keys //: list(path = num)
	/// Window id -> editor key -> preference types read when this answer was last sent.
	var/list/window_editor_data_versions //: list(text = text|list(text = num))
	/// window id -> editor keys whose catalog the window asked for while it was still building: sent once built.
	var/list/catalogs_wanted_by_window //: list(text = list(json))
	/// window id -> tabs the window asked for that have no page: the next answer names them (gone_categories).
	var/list/gone_by_window //: list(text = list(json))
	/// Editor keys whose catalog this player's catalog job still has to build, and whether that job runs.
	var/list/catalog_build_queue //: list(text)
	var/catalog_build_running = FALSE as num
	/// TRUE while the catalog job builds one (a build outside it is an answer building inline, counted and logged).
	var/catalog_step_running = FALSE as num
	/// Counters of one window open, logged when it closes (PREFS_OPEN_COUNTERS) and reset: answers sent, catalogs built by the job and
	/// inline (must stay 0), preview requests (edits) and previews rendered (at most one per edit).
	var/creator_answers_sent = 0 as num
	var/creator_catalogs_built_in_job = 0 as num
	var/creator_catalogs_built_inline = 0 as num
	var/creator_pages_built_in_job = 0 as num
	var/creator_pages_built_inline = 0 as num
	var/preview_requests = 0 as num
	var/previews_rendered = 0 as num
	/// The preview mannequin's body as last built (the mannequin, a relation, and the settings its body is made from): copy_to() skips
	/// set_species() and the parts rebuild while both still hold.
	var/mob/living/carbon/human/mannequin_body
	var/mannequin_body_key as text|null

CAPABILITIES(/datum/preferences)
	op("preview_slot", ui_act("preview_slot", arg("owner", schema_text(128)), arg("decision", schema_text(16))), then(PROC_REF(ui_act_preview_slot)))
	op("save", ui_act("save", arg("owner", schema_text(128), optional = TRUE)), then(PROC_REF(ui_act_save)))
	op("reload", ui_act(), then(PROC_REF(ui_act_reload)))
	op("open_tool", ui_act("open_tool", arg("tool", schema_text(64))), then(PROC_REF(ui_act_open_tool)))
	op("cycle_background", ui_act(), then(PROC_REF(ui_act_cycle_background)))
	op("resend_preview", ui_act(), then(PROC_REF(ui_act_resend_preview)))
	owns_one(nameof(savefile), /datum/json_savefile)
	owns_many(nameof(middleware), /datum/preference_middleware)
	interface("PreferencesMenu", title = "Preferences", state = nameof(GLOB.tgui_always_state), forwards = nameof(middleware))
	ui_shape(active_slot = int(), window = int(), character_profiles = list_of(nullable(schema_text())), character_preferences = row(game_preferences = map_of(schema_text(), schema_any())), preview_mode = bool(), saved_notification = bool(), persistence = schema_text(32), character_preview_version = int(), character_preview_background = schema_text(), character_preview_assets = row(south = nullable(schema_text()), north = nullable(schema_text()), east = nullable(schema_text()), west = nullable(schema_text()), bg = nullable(schema_text())), server_profile = row(pre_backend_ms = num(), preview_render_ms = num()), catalog_cache_key = schema_text(), open_category = schema_text(), category_index = list_of(schema_text()), structure_version = int(), gone_categories = list_of(schema_text()), category_patch = map_of(schema_text(), row()), current_values = map_of(schema_text(), schema_any()), color_links = map_of(schema_text(), schema_text()), editor_data = row(birthday = nullable(pref_editor_birthday()), body_markings = nullable(pref_editor_body_markings()), color_glow = nullable(pref_editor_color_glow()), ear_secondary = nullable(pref_editor_ear_secondary()), faction_affiliations = nullable(pref_editor_faction_affiliations()), flavor = nullable(pref_editor_flavor()), language = nullable(pref_editor_language()), loadout = nullable(pref_editor_loadout()), mind_body = nullable(pref_editor_mind_body()), nif_status = nullable(pref_editor_nif_status()), occupation = nullable(pref_editor_occupation()), organs = nullable(pref_editor_organs()), robot_chassis = nullable(pref_editor_robot_chassis()), species_picker = nullable(pref_editor_species_picker()), trait_picker = nullable(pref_editor_trait_picker()), vore_bellies = nullable(pref_editor_vore_bellies()), vore_prefs = nullable(pref_editor_vore_prefs()), vore_rules = nullable(pref_editor_vore_rules())), editor_versions = map_of(schema_text(), one_of(num(), schema_text())), editor_static_patch = nullable(row(birthday = nullable(pref_editor_birthday_static()), body_markings = nullable(pref_editor_body_markings_static()), faction_affiliations = nullable(pref_editor_faction_affiliations_static()), flavor = nullable(pref_editor_flavor_static()), language = nullable(pref_editor_language_static()), loadout = nullable(pref_editor_loadout_static()), mind_body = nullable(pref_editor_mind_body_static()), occupation = nullable(pref_editor_occupation_static()), organs = nullable(pref_editor_organs_static()), robot_chassis = nullable(pref_editor_robot_chassis_static()), species_picker = nullable(pref_editor_species_picker_static()), trait_picker = nullable(pref_editor_trait_picker_static()), vore_bellies = nullable(pref_editor_vore_bellies_static()))), catalog_build_ms = num(), text_markers = map_of(schema_text(), schema_text())) // editor_data / editor_static_patch: one nullable field per shown editor (null = not sent this time), each editor's shape declared beside its build_ui_data() in preferences/editors/; current_values and category_patch stay open (a pref's value and widget props are whatever that pref declares), typed by fluffstation/PreferencesMenu/types.ts
	op("load", ui_act("load"), then(PROC_REF(ui_act_load)))
	op("resetslot", ui_act("resetslot"), needs(req(PROC_REF(slot_reset_refusal))), asks(/datum/prompt/choice/preference_slot_reset, fields = list("question" = "This will reset the current slot. Continue?"), step = "first", when_proc = PROC_REF(slot_reset_open)), asks(/datum/prompt/choice/preference_slot_reset, fields = list("question" = "Are you completely sure that you want to reset this character slot?"), step = "second", when_proc = PROC_REF(slot_reset_confirmed_once)), then(PROC_REF(ui_act_resetslot)))
	op("copy", ui_act("copy"), needs(req(PROC_REF(slot_reset_refusal))), then(PROC_REF(ui_act_copy)))
	op("refresh_character_preview", ui_act("refresh_character_preview"), then(PROC_REF(ui_act_refresh_character_preview)))
	op("set_preference", ui_act("set_preference", arg("preference", schema_text(4096)), arg("value")), then(PROC_REF(ui_act_set_preference)))
	op("set_color_preference", ui_act("set_color_preference", arg("preference", schema_text(4096))), asks(/datum/prompt/color/prefs/entry, fields = list("question" = "Select new color", "default" = computed(PROC_REF(color_pref_default)), "preferences" = computed(PROC_REF(prefs_self)), "pref_key" = computed(PROC_REF(color_pref_key))), step = "color", when_proc = PROC_REF(color_pref_valid)), then(PROC_REF(ui_act_set_color_preference)))
	ref_one(nameof(client))
	ref_one(nameof(mannequin_body))

/datum/preferences/New(client/C)
	rel_set(src, nameof(client), C)

	for(var/middleware_type /*: path /datum/preference_middleware */ in subtypesof(/datum/preference_middleware))
		rel_add(src, nameof(middleware), new middleware_type(src))

	if(istype(C)) // IS_CLIENT_OR_MOCK
		client_ckey = C.ckey
		load_and_save = !IsGuestKey(C.key)
		load_path(C.ckey)
		// no legacy BYOND savefile migration on this fork.
	else
		CRASH("attempted to create a preferences datum without a client or mock!")
	load_savefile()

	// Bay player_setup instantiation deleted; new system needs no setup datum.

	var/loaded_preferences_successfully = load_preferences()
	if(loaded_preferences_successfully)
		if(load_character())
			return

	// Didn't load a character, so let's randomize
	set_biological_gender(pick(MALE, FEMALE))
	update_preference_by_type(/datum/preference/name/real_name, random_name(read_preference(/datum/preference/choiced/gender/identifying), read_preference(/datum/preference/choiced/species)))
	update_preference_by_type(/datum/preference/text/human/b_type, RANDOM_BLOOD_TYPE) // migrated

	if(client())
		apply_all_client_preferences()

	if(!loaded_preferences_successfully)
		save_preferences()
	save_character() // Save random character


// in-flight character preview renders discard their result.
/datum/preferences/on_destroy(force as num)
	preview_generation++
	..()

// transactional batching for constraint cascades and editor actions.
// Wrap multiple update_preference() calls in update_many(); all the writes are coalesced
// into a single save flush at the end. Calls nest safely.
/datum/preferences/proc/begin_update_batch() as null
	save_batch_depth += 1

/datum/preferences/proc/end_update_batch() as null
	save_batch_depth -= 1
	if(save_batch_depth < 0)
		stack_trace("end_update_batch() called more times than begin_update_batch() on [client_ckey]'s prefs")
		save_batch_depth = 0
	if(save_batch_depth == 0 && save_batch_dirty)
		if(!save_character())
			return
		if((!preview_slot_data || length(recently_updated_keys)) && !save_preferences(TRUE))
			if(savefile?.write_failed)
				SScharacter_setup.queue_preferences_save(src)
			return
		save_batch_dirty = FALSE

/datum/preferences/ui_opening(mob/user, datum/tgui/ui)
	..()
	// Only the character editor uses the fixed character frame. Game options
	// and keybindings share the interface but have a different native size.
	ui.early_shell = current_window == PREFERENCE_TAB_CHARACTER_PREFERENCES

/datum/preferences/proc/ShowChoices(mob/user) as null
	if(!user || !user.client)
		return

	if(!get_mob_by_key(client_ckey))
		to_chat(user, span_danger("No mob exists for the given client!"), type = MESSAGE_TYPE_WARNING)
		return

	// Open first; a cold preview is composed on a fresh tick and streamed into
	// the visible window instead of blocking the initial backend payload.
	set_current_window(PREFERENCE_TAB_CHARACTER_PREFERENCES)
	set_open_requested_at(REALTIMEOFDAY)
	tgui_interact(user)
	ensure_character_preview("lobby ShowChoices")

/// Every way of opening the character setup window calls this after tgui_interact(): a window opened with no preview rendered yet shows an empty
/// pane, because only a render fills character_preview_b64 and only a changed preference starts one. The escape menu's Character setup verb used to open the window
/// alone, so a player who had not touched a preference this session (every in-round player) never got a preview. TRUE when a render was queued.
/datum/preferences/proc/ensure_character_preview(source as text) as num
	if(character_preview_b64)
		log_world("preferences preview ([client_ckey]): window opened from [source], frames already cached (version [preview_version], unsent=[preview_unsent])")
		return FALSE
	// A retry from the UI may arrive before a delayed timer has polled the
	// finished iconforge jobs. Collect this generation without restarting it.
	if(preview_jobs_in_flight)
		for(var/datum/preview_poll/poll as anything in SScharacter_setup.preview_polls)
			if(poll.prefs == src && poll.polling && poll.state[1] == preview_generation)
				poll.poll_step(null)
				break
		return FALSE
	log_world("preferences preview ([client_ckey]): window opened from [source] with no frames yet, rendering")
	update_preview_icon_lazy() // deferred: renders on a fresh tick
	return TRUE

/datum/preferences/proc/update_character_previews(mob/living/carbon/human/mannequin, south_only = FALSE as num) as null
	SHOULD_NOT_SLEEP(TRUE)
	if(!mannequin)
		return
	// bake size_multiplier + species icon scale into the flattened
	// PNG. getFlatIcon ignores the mannequin's matrix transform (that's how
	// in-world rendering applies size), so without this Scale() step the
	// preview ignores the size slider entirely.
	var/size_multiplier = read_preference(/datum/preference/numeric/human/size_multiplier) || 1
	var/scale_x = size_multiplier * (mannequin.species?.icon_scale_x || 1)
	var/scale_y = size_multiplier * (mannequin.species?.icon_scale_y || 1)
	queue_subject_preview(mannequin, south_only, scale_x, scale_y, mannequin)

/// Only a private mannequin can be turned. Other subjects supply frozen images.
/datum/preferences/proc/queue_subject_preview(image/subject, south_only = FALSE as num, scale_x = 1 as num, scale_y = 1 as num, mob/redraw) as null
	SHOULD_NOT_SLEEP(TRUE)
	var/list/dirs /*: list(text = num) */ = south_only ? list("south" = SOUTH) : list("south" = SOUTH, "north" = NORTH, "east" = EAST, "west" = WEST)
	var/force_sync = preview_force_sync
	preview_force_sync = FALSE
	var/datum/preview_flattener/flattener = new
	var/list/sprites = list()
	var/list/ready /*: list(text = null|num|text) */ = list()
	for(var/dir_key in dirs)
		var/dir = dirs[dir_key]
		if(redraw)
			redraw.set_dir(dir)
			draw_now(redraw)
		if(!force_sync)
			var/list/flat_result = flattener.flatten(subject, dir)
			if(flat_result && !flattener.unsupported)
				sprites[dir_key] = flat_result[1]
				continue
			last_preview_fallback = flattener.unsupported || "nothing to render"
			flattener.unsupported = null
		ready[dir_key] = preview_icon_to_b64(getFlatIcon(subject, defdir = dir, no_anim = TRUE), scale_x, scale_y)
	queue_preview_render(sprites, ready, scale_x, scale_y)

/datum/preferences/proc/clear_character_previews() as null
	preview_generation++
	set_preview_version(preview_version + 1)
	set_preview_unsent(TRUE)
	set_character_preview_b64(null)


/datum/preferences/proc/copy_to(mob/living/carbon/human/character, icon_updates = TRUE as num) as null
	// sanitize via the new registry-walking sanitize_preferences() instead of the
	// deleted Bay player_setup.sanitize_setup() chain.
	sanitize_preferences()

	// This needs to happen before anything else becuase it sets some variables.
	var/copy_started = TICK_USAGE_REAL
	var/list/step_ms /*: list(text = num) */ = list()
	var/step_started = TICK_USAGE_REAL
	var/species_name = read_preference(/datum/preference/choiced/species)
	var/body_kept = FALSE
	if(ismannequin(character))
		// The preview mannequin is reused across renders. Its body is rebuilt (set_species, then the species' own parts, so a limb an earlier
		// render amputated or made robotic does not stay that way after the setting is restored) only when what the body is made from
		// changed since it was last built; an edit of anything else (a colour, a name, a loadout item) keeps it (100-1100 ms a render).
		var/body_key = mannequin_body_key_now()
		if(mannequin_body != character || body_key != mannequin_body_key || character.species?.name != species_name)
			// A successful species change already creates the full organ set.
			// A same-species change (e.g. restoring a limb) still needs a reset.
			if(!character.set_species(species_name))
				character.species.create_organs(character)
			rel_set(src, nameof(mannequin_body), character)
			mannequin_body_key = body_key
			log_world("preferences preview ([client_ckey]): the mannequin's body rebuilt as [character.species.name] (its body settings changed) before the limb settings apply")
		else
			body_kept = TRUE
	else
		character.set_species(species_name)
	step_ms["set_species"] = TICK_DELTA_TO_MS(TICK_USAGE_REAL - step_started)
	// Special Case: This references variables owned by two different datums, so do it here.
	// apply pipeline:
	//   1. Per-pref apply() walks every PREFERENCE_CHARACTER pref in priority order.
	//   2. /datum/preference_apply_hook subtypes run after, for cross-pref orchestration that
	//      doesn't fit a single pref (name sanitization, species/trait synthesis, organ apply,
	//      markings overlay rebuild, NIF spawn, body backup, finalize).
	//   Bay player_setup.copy_to_mob() is no longer called; all its logic has moved to
	//   per-pref apply_to_human and /datum/preference_apply_hook subtypes.
	var/prefs_started = TICK_USAGE_REAL
	for(var/datum/preference/preference as anything in get_preferences_in_priority_order())
		if(preference.savefile_identifier != PREFERENCE_CHARACTER)
			continue

		step_started = TICK_USAGE_REAL
		preference.apply(character, read_preference(preference.type), src)
		step_ms["pref [preference.type]"] = TICK_DELTA_TO_MS(TICK_USAGE_REAL - step_started)
	var/prefs_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - prefs_started)

	var/hooks_started = TICK_USAGE_REAL
	for(var/datum/preference_apply_hook/hook as anything in GLOB.preference_apply_hooks)
		if(hook.skip_on_preview && ismannequin(character))
			continue
		step_started = TICK_USAGE_REAL
		hook.apply(character, src)
		step_ms["hook [hook.type]"] = TICK_DELTA_TO_MS(TICK_USAGE_REAL - step_started)
	var/hooks_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - hooks_started)

	// Sync up all their organs one final time. force_update_limbs + regenerate_icons are
	// already handled by /datum/preference_apply_hook/finalize; we still need the body /
	// mutation / underwear / hair passes that aren't part of the hook.
	step_started = TICK_USAGE_REAL
	character.force_update_organs()
	step_ms["force_update_organs"] = TICK_DELTA_TO_MS(TICK_USAGE_REAL - step_started)

	// JOIN_TIMING: where a character's preference application goes; only the steps over 5 ms are listed.
	var/total_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - copy_started)
	if(total_ms >= 20)
		var/slow = ""
		for(var/step_name in step_ms)
			if(step_ms[step_name] >= 5)
				slow += ", [step_name] [round(step_ms[step_name], 0.1)] ms"
		log_world("JOIN_TIMING_PREFS: copy_to [round(total_ms, 0.1)] ms (per-pref applies [round(prefs_ms, 0.1)] ms, hooks [round(hooks_ms, 0.1)] ms)[body_kept ? ", mannequin body kept" : ""][slow]")

/// What the preview mannequin's body is built from: the species (and a custom species' base), the limb and organ settings, the legs. A change
/// of any of them rebuilds the body in copy_to(); every other setting applies over the kept one.
/datum/preferences/proc/mannequin_body_key_now() as text
	return json_encode(list(
		read_preference(/datum/preference/choiced/species),
		read_preference(/datum/preference/text/human/custom_base),
		read_preference_raw(/datum/preference/organ_data),
		read_preference_raw(/datum/preference/rlimb_data),
		read_preference(/datum/preference/toggle/human/digitigrade),
	))

/datum/preferences/proc/open_load_dialog(mob/user) as null
	return slot_dialog_stage(user, FALSE)

/datum/preferences/proc/open_copy_dialog(mob/user) as null
	return slot_dialog_stage(user, TRUE)

/datum/preferences/proc/slot_dialog_stage(mob/user, copying as num, selected = null as text, confirmation = null, continuing = FALSE as num) as null
	if(preview_slot_data)
		selecting_slots = FALSE
		return
	if(!continuing && selecting_slots)
		to_chat(user, span_warning("You already have a slot selection dialog open!"))
		return
	if(!savefile || savefile.load_failed || !ismob(user) || QDELETED(user) || user.client != client())
		selecting_slots = FALSE
		return

	var/default
	var/list/charlist /*: list(text = num) */ = list()

	for(var/i in 1 to CONFIG_GET(number/character_slots))
		var/list/save_data = savefile.get_entry("character[i]", list())
		var/name = save_data["real_name"]
		var/nickname = save_data["nickname"]
		if(!name)
			name = "[i] - \[Unused Slot\]"
		else if(i == default_slot)
			name = "►[i] - [name]"
		else
			name = "[i] - [name]"
		if(i == default_slot)
			default = "[name][nickname ? " ([nickname])" : ""]"
		charlist["[name][nickname ? " ([nickname])" : ""]"] = i

	if(isnull(selected))
		selecting_slots = TRUE
		var/datum/request/opened = open_request(src, /datum/prompt/choice/preferences_slot_dialog, PROC_REF(slot_dialog_answered), answerer = user, copying = copying, question = copying ? "Select a character to COPY TO:" : "Select a character to load:", title = copying ? "Copy Slot" : "Load Slot", choices = charlist, default = copying ? null : default)
		if(!opened || !opened.is_open())
			selecting_slots = FALSE
		return
	if(!selected)
		selecting_slots = FALSE
		return
	var/slotnum = charlist[selected]
	if(!slotnum)
		selecting_slots = FALSE
		log_world("## ERROR Player picked [selected] slot to [copying ? "copy to" : "load"], but that wasn't one we sent.")
		return
	if(copying && isnull(confirmation))
		var/datum/request/opened_confirmation = open_request(src, /datum/prompt/choice/preferences_slot_confirmation, PROC_REF(slot_confirmation_answered), answerer = user, selected_label = selected, question = "Are you sure you want to override slot [slotnum], [selected]'s savedata?")
		if(!opened_confirmation || !opened_confirmation.is_open())
			selecting_slots = FALSE
		return
	selecting_slots = FALSE
	// The open slot's unsaved belly edits are saved to it before another slot is loaded or written.
	belly_setup_flush("before a slot [copying ? "copy" : "load"]")
	if(copying)
		if(confirmation != "Yes")
			return
		save_character()
		overwrite_character(slotnum)
		save_character(TRUE)
		save_preferences()
		load_preferences(TRUE)
		load_character()
		user.client?.prefs_vr.load_vore()
		belly_setup_rebuild(null, "slot copied")
		ShowChoices(user)

	else
		save_character()
		load_preferences(TRUE)
		if(!load_character(slotnum))
			to_chat(user, span_warning("Could not load slot [slotnum]. Your current character is still selected."))
			return
		user.client?.prefs_vr.load_vore()
		sanitize_preferences()
		save_preferences()
		belly_setup_rebuild(null, "slot [slotnum] loaded")
		ShowChoices(user)

// vanity_copy_to rewritten to ride the same /datum/preference apply pipeline as
// copy_to(), with a curated list of "vanity-scope" pref types so we only touch appearance/
// identity bits. The bool flags select which subsets get copied; the heavy lifting
// (species-filtered accessory resolution, markings overlay rebuild, name sanitization
// with surname injection) is delegated to the existing apply_hooks.
//
// This replaces what was a ~200-line snowflake duplicate-write proc.
/datum/preferences/proc/vanity_copy_to(mob/living/carbon/human/character, copy_name as num, copy_flavour = TRUE as num, copy_ooc_notes = FALSE as num, convert_to_prosthetics = FALSE as num, apply_bloodtype = TRUE as num) as null
	// Atomic batch so any constraint cascades from the writes below coalesce into one save.
	PREF_TRANSACTION_BEGIN(src)

	for(var/preference_type in GLOB.vanity_pref_types)
		// b_type is skipped unless apply_bloodtype; flavor_texts unless copy_flavour;
		// ooc_notes_* unless copy_ooc_notes; name/nickname unless copy_name.
		if(preference_type == /datum/preference/text/human/b_type && !apply_bloodtype)
			continue
		if(preference_type == /datum/preference/flavor_texts && !copy_flavour)
			continue
		if((preference_type == /datum/preference/name/real_name || preference_type == /datum/preference/name/nickname) && !copy_name)
			continue
		if(preference_type in GLOB.vanity_ooc_pref_types)
			if(!copy_ooc_notes)
				continue
		var/datum/preference/pref = GLOB.preference_entries[preference_type]
		if(!pref)
			continue
		pref.apply(character, read_preference(preference_type), src)

	// Cross-pref orchestration that the per-pref apply() can't express alone.
	if(copy_name)
		var/datum/preference_apply_hook/name_sanitization/name_hook = locate_in_list(GLOB.preference_apply_hooks, /datum/preference_apply_hook/name_sanitization)
		if(name_hook)
			name_hook.apply(character, src)

	var/datum/preference_apply_hook/gender/gender_hook = locate_in_list(GLOB.preference_apply_hooks, /datum/preference_apply_hook/gender)
	if(gender_hook)
		gender_hook.apply(character, src)

	var/datum/preference_apply_hook/accessories/accessory_hook = locate_in_list(GLOB.preference_apply_hooks, /datum/preference_apply_hook/accessories)
	if(accessory_hook)
		accessory_hook.apply(character, src)

	var/datum/preference_apply_hook/markings/markings_hook = locate_in_list(GLOB.preference_apply_hooks, /datum/preference_apply_hook/markings)
	if(markings_hook)
		markings_hook.apply(character, src)

	// Protean reconstitutor path — same prosthetic conversion logic the old proc had.
	if(convert_to_prosthetics)
		var/list/pref_organ_data /*: list(text = text) */ = read_preference(/datum/preference/organ_data)
		var/list/pref_rlimb_data /*: list(text = text) */ = read_preference(/datum/preference/rlimb_data)
		var/list/organs_to_edit = list()
		for(var/name in list(BP_TORSO, BP_HEAD, BP_GROIN, BP_L_ARM, BP_R_ARM, BP_L_HAND, BP_R_HAND, BP_L_LEG, BP_R_LEG, BP_L_FOOT, BP_R_FOOT))
			var/obj/item/organ/external/O = character.organs_by_name[name]
			if(O)
				var/x = organs_to_edit.Find(O.parent_organ)
				if(x == 0)
					organs_to_edit += name
				else
					organs_to_edit.Insert(x + (O.is_nanoform() ? 1 : 0), name)
		for(var/name in organs_to_edit)
			var/status = pref_organ_data[name]
			var/obj/item/organ/external/O = character.organs_by_name[name]
			if(!O)
				continue
			if(status == "amputated" || limb_lost_through(pref_organ_data, name))
				continue
			else if(status == "cyborg")
				O.robotize(pref_rlimb_data[name])
			else
				var/bodytype
				var/_custom_base = read_preference(/datum/preference/text/human/custom_base)
				var/datum/species/selected_species = GLOB.all_species[read_preference(/datum/preference/choiced/species)]
				if(selected_species.selects_bodytype && _custom_base)
					bodytype = _custom_base
				else
					bodytype = selected_species.get_bodytype()
				var/dsi_company = GLOB.dsi_to_species[bodytype] || "DSI - Adaptive"
				O.robotize(dsi_company)

	// Size-trait overlay still needs to run for the vanity case (the trait_synthesis
	// apply_hook is intentionally NOT called here — we don't want produceCopy()).
	character.species?.blood_color = text_or_null(read_preference(/datum/preference/color/human/blood_color))

	var/static/list/traits_to_copy /*: list(path) */ = list(/datum/trait/neutral/tall,
									/datum/trait/neutral/taller,
									/datum/trait/neutral/tallest,
									/datum/trait/neutral/short,
									/datum/trait/neutral/shorter,
									/datum/trait/neutral/shortest,
									/datum/trait/neutral/obese,
									/datum/trait/neutral/fat,
									/datum/trait/neutral/thin,
									/datum/trait/neutral/thinner,
									/datum/trait/neutral/micro_size_down,
									/datum/trait/neutral/micro_size_up)
	if(character.species)
		// species is PROTO: mutate the mob's private copy, never the shared prototype
		var/datum/species/own_species = rel_private(character, nameof(character.species))
		own_species.set_micro_size_mod(0)
		own_species.set_icon_scale_x(1)
		own_species.set_icon_scale_y(1)
		for(var/trait in read_preference(/datum/preference/typed_list/traits/neu_traits)) // typed_list pref base
			if(trait in traits_to_copy)
				var/datum/trait/instance = GLOB.all_traits[trait]
				if(!instance)
					continue
				for(var/key, value in instance.var_changes)
					if(!own_species.set_acceptance_shape_field(key, value))
						own_species.set_var_by_name(key, value)
	character.update_transform()

	// Snowflake shapeshifter bodytype derivation — this is what makes vanity_copy_to
	// different from the standard apply pipeline. Resolve the custom_base into the species'
	// vanity_base_fit so the shapeshifter renders the new body without losing the original
	// species datum.
	var/_custom_base = read_preference(/datum/preference/text/human/custom_base)
	var/datum/species/selected_species = GLOB.all_species[read_preference(/datum/preference/choiced/species)]
	var/bodytype_selected
	if(selected_species.selects_bodytype && _custom_base)
		bodytype_selected = _custom_base
	else
		bodytype_selected = selected_species.get_bodytype(character)
	character.dna.base_species = text_or_null(bodytype_selected)
	var/datum/species/private_species = rel_private(character, nameof(character.species)) // PROTO: private copy
	private_species.set_base_species(text_or_null(bodytype_selected))
	private_species.set_icobase(private_species.get_icobase())
	private_species.deform = private_species.get_icobase(get_deform = TRUE)
	private_species.vanity_base_fit = text_or_null(bodytype_selected)
	if(istype(character.species, /datum/species/shapeshifter))
		character.set_wrapped_bodytype(bodytype_selected)

	// Finalize: same post-apply work the /datum/preference_apply_hook/finalize hook does.
	for(var/obj/item/clothing/O in contents_of(character))
		O.handle_digitigrade(character)
	if(character.dna)
		character.dna.ResetUIFrom(character)
	character.force_update_limbs()

	PREF_TRANSACTION_END(src)

// metadata_maybes/metadata_favs/matadata_ooc_style were dead declarations
// (never referenced anywhere); equivalent functionality is on /datum/preference/text/living/ooc_notes_{maybes,favs} and /datum/preference/toggle/living/ooc_notes_style. Deleted.
// job_other_low/med/high migrated to /datum/preference/numeric/human/job_other_* subtypes; declarations deleted.

// show_in_directory, directory_*, sensorpref, auto_backup_implant migrated to /datum/preference subtypes
// (see code/content/client/preferences/types/character/directory.dm).

/// The client this refers to (a relation view: null once that is deleted).
/datum/preferences/proc/client() as /client
	return client

/datum/prompt/choice/preferences_slot_dialog
	timeout = 0
	recheck_on_open = TRUE
	var/copying = FALSE as num

/datum/prompt/choice/preferences_slot_dialog/recheck_extra()
	var/datum/preferences/preferences = owner
	var/mob/user = answerer
	return !istype(preferences) || QDELETED(preferences) || !istype(user) || QDELETED(user) ? "gone" : null

/datum/prompt/choice/preferences_slot_confirmation
	title = "Confirm Override"
	choices = list("No", "Yes")
	buttons = TRUE
	timeout = 0
	recheck_on_open = TRUE
	var/selected_label //: text|null

/datum/prompt/choice/preferences_slot_confirmation/recheck_extra()
	var/datum/preferences/preferences = owner
	var/mob/user = answerer
	return !istype(preferences) || QDELETED(preferences) || !istype(user) || QDELETED(user) ? "gone" : null

/datum/preferences/proc/slot_dialog_answered(datum/act/request/context) as null
	if(!context.answer)
		selecting_slots = FALSE
		return
	var/datum/prompt/choice/preferences_slot_dialog/ask = context.answer
	slot_dialog_stage(ask.answerer, ask.copying, ask.value, continuing = TRUE)
	SStgui.update_uis(src)

/datum/preferences/proc/slot_confirmation_answered(datum/act/request/context) as null
	if(!context.answer)
		selecting_slots = FALSE
		return
	var/datum/prompt/choice/preferences_slot_confirmation/ask = context.answer
	slot_dialog_stage(ask.answerer, TRUE, ask.selected_label, ask.value, TRUE)
	SStgui.update_uis(src)
