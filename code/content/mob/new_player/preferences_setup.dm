/datum/preferences

/datum/preferences/proc/randomise_appearance_prefs_update(randomize_flags = ALL, datum/species/current_species) as null
	randomise_appearance_prefs(randomize_flags, current_species)

/datum/preferences/proc/randomise_appearance_prefs_write(randomize_flags = ALL, datum/species/current_species) as null
	randomise_appearance_prefs(randomize_flags, current_species, TRUE)

/// Fully randomizes everything in the character.
/datum/preferences/proc/randomise_appearance_prefs(randomize_flags = ALL, datum/species/current_species, write = FALSE as num) as null
	for (var/datum/preference/preference as anything in get_preferences_in_priority_order())
		if (!preference.included_in_randomization_flags(randomize_flags))
			continue
		if (preference.is_randomizable())
			if(write)
				write_preference(preference, preference.create_random_value(src, current_species))
			else
				update_preference(preference, preference.create_random_value(src, current_species))

/datum/preferences/proc/randomize_hair_color(target = "hair" as text) as null
	if(prob (75) && target == "facial") // Chance to inherit hair color
		update_preference_by_type(/datum/preference/color/human/facial_color, read_preference(/datum/preference/color/human/hair_color))
		return

	var/red
	var/green
	var/blue

	var/col = pick ("blonde", "black", "chestnut", "copper", "brown", "wheat", "old", "punk")
	switch(col)
		if("blonde")
			red = 255
			green = 255
			blue = 0
		if("black")
			red = 0
			green = 0
			blue = 0
		if("chestnut")
			red = 153
			green = 102
			blue = 51
		if("copper")
			red = 255
			green = 153
			blue = 0
		if("brown")
			red = 102
			green = 51
			blue = 0
		if("wheat")
			red = 255
			green = 255
			blue = 153
		if("old")
			red = rand (100, 255)
			green = red
			blue = red
		if("punk")
			red = rand (0, 255)
			green = rand (0, 255)
			blue = rand (0, 255)

	red = max(min(red + rand (-25, 25), 255), 0)
	green = max(min(green + rand (-25, 25), 255), 0)
	blue = max(min(blue + rand (-25, 25), 255), 0)

	switch(target)
		if("hair")
			update_preference_by_type(/datum/preference/color/human/hair_color, rgb(red, green, blue))
		if("facial")
			update_preference_by_type(/datum/preference/color/human/facial_color, rgb(red, green, blue))

/datum/preferences/proc/randomize_eyes_color() as null
	var/red
	var/green
	var/blue

	var/col = pick ("black", "grey", "brown", "chestnut", "blue", "lightblue", "green", "albino")
	switch(col)
		if("black")
			red = 0
			green = 0
			blue = 0
		if("grey")
			red = rand (100, 200)
			green = red
			blue = red
		if("brown")
			red = 102
			green = 51
			blue = 0
		if("chestnut")
			red = 153
			green = 102
			blue = 0
		if("blue")
			red = 51
			green = 102
			blue = 204
		if("lightblue")
			red = 102
			green = 204
			blue = 255
		if("green")
			red = 0
			green = 102
			blue = 0
		if("albino")
			red = rand (200, 255)
			green = rand (0, 150)
			blue = rand (0, 150)

	red = max(min(red + rand (-25, 25), 255), 0)
	green = max(min(green + rand (-25, 25), 255), 0)
	blue = max(min(blue + rand (-25, 25), 255), 0)

	update_preference_by_type(/datum/preference/color/human/eyes_color, rgb(red, green, blue))

/datum/preferences/proc/randomize_skin_color() as null
	var/red
	var/green
	var/blue

	var/col = pick ("black", "grey", "brown", "chestnut", "blue", "lightblue", "green", "albino")
	switch(col)
		if("black")
			red = 0
			green = 0
			blue = 0
		if("grey")
			red = rand (100, 200)
			green = red
			blue = red
		if("brown")
			red = 102
			green = 51
			blue = 0
		if("chestnut")
			red = 153
			green = 102
			blue = 0
		if("blue")
			red = 51
			green = 102
			blue = 204
		if("lightblue")
			red = 102
			green = 204
			blue = 255
		if("green")
			red = 0
			green = 102
			blue = 0
		if("albino")
			red = rand (200, 255)
			green = rand (0, 150)
			blue = rand (0, 150)

	red = max(min(red + rand (-25, 25), 255), 0)
	green = max(min(green + rand (-25, 25), 255), 0)
	blue = max(min(blue + rand (-25, 25), 255), 0)

	update_preference_by_type(/datum/preference/color/human/skin_color, rgb(red, green, blue))

/// show_outfit: job outfit and loadout whatever the preview toggles say, and the job whose loadout is being edited comes first (the loadout tab).
/datum/preferences/proc/dress_preview_mob(mob/living/carbon/human/mannequin, show_outfit = FALSE as num) as null
	if(!mannequin.dna) // Special handling for preview icons before SSAtoms has initailized.
		rel_set(mannequin, nameof(mannequin.dna), new /datum/dna(null))
	copy_to(mannequin, TRUE)

	// The two preview toggles; the loadout tab (show_outfit) shows both whatever they say.
	var/_preview_loadout = show_outfit || read_preference(/datum/preference/toggle/human/preview_loadout)
	var/_preview_job = show_outfit || read_preference(/datum/preference/toggle/human/preview_job)
	if(!_preview_loadout && !_preview_job)
		return

	// was 25 lines of department-switch logic duplicated with get_highest_job().
	// Single call now; the visitor sentinel is the explicit prefer_visitor_role pref. For
	// the preview the visitor case wants JOB_ALT_VISITOR rather than the get_highest_job
	// fallback of JOB_ALT_ASSISTANT, so handle that special case here. Fall back to
	// Intern for new players with no priorities so the preview shows the default kit.
	//
	// Loadout-key override: when the player is editing a per-job loadout (e.g. Captain),
	// the preview should reflect THAT job's effective kit, not whatever their highest
	// priority happens to be. Otherwise editing the Captain loadout previews as Intern
	// and the Captain-only items don't show. Default loadout falls through to the
	// normal highest-job resolution.
	var/datum/job/previewJob
	if(client() && ispAI(client().mob))
		previewJob = null  // pAI clients get no preview job equip.
	else if(read_preference(/datum/preference/toggle/human/prefer_visitor_role) && !(show_outfit && SSjob.get_job(read_preference(/datum/preference/text/human/gear_slot))))
		previewJob = SSjob.get_job(JOB_ALT_VISITOR)
	else
		var/_loadout_key = read_preference(/datum/preference/text/human/gear_slot)
		var/datum/job/loadout_target_job
		if(istext(_loadout_key) && _loadout_key != "_default")
			loadout_target_job = SSjob.get_job(_loadout_key)
		previewJob = loadout_target_job || get_highest_job() || SSjob.get_job(JOB_INTERN)

	// equip job FIRST, then loadout. Previously the order was loadout-then-job,
	// but `mob_can_equip` rejects equipping into an occupied slot AND `equip_to_slot_or_del`
	// silently qdels the rejected item, so a job whose outfit overlapped a loadout slot was
	// trying to (correctly) refuse to equip — but in practice some items still bled through
	// due to subtle equip ordering bugs. Equipping the job first and then the loadout means
	// the loadout layer is unambiguously "on top" and the player's customisations always win.
	if(_preview_job && previewJob)
		mannequin.set_job(previewJob.title)
		var/list/alt_titles /*: list(text = text) */ = read_preference(/datum/preference/player_alt_titles)
		previewJob.equip_preview(mannequin, islist(alt_titles) ? alt_titles[previewJob.title] : null)

	if(_preview_loadout && !(previewJob && _preview_job && (previewJob.type == /datum/job/ai || previewJob.type == /datum/job/cyborg)))
		// migrated gear_list/gear_slot
		var/list/equipped_slots /*: list(text) */ = list()
		// per-job loadout. Use the preview job's title to pick the right loadout
		// list, falling back to "_default". Was: gear_list[gear_slot] (single shared list).
		var/preview_slot = show_outfit ? read_preference(/datum/preference/text/human/gear_slot) : previewJob?.title
		var/list/active_gear_list = get_loadout_for_job(preview_slot == "_default" ? null : preview_slot)
		for(var/thing in active_gear_list)
			var/datum/gear/G = GLOB.gear_datums[thing]
			if(G)
				var/permitted = 0
				if(!G.allowed_roles)
					permitted = 1
				else if(!previewJob)
					permitted = 0
				else
					for(var/job_name in G.allowed_roles)
						if(previewJob.title == job_name)
							permitted = 1

				if(G.whitelisted && (G.whitelisted != mannequin.species.name && G.whitelisted != mannequin.species.base_species))
					permitted = 0

				if(!permitted)
					continue

				if(G.slot && !(G.slot in equipped_slots))
					// Evict whatever the job equipped here so the loadout item takes priority.
					// Skip eviction for SLOT_ID_TIE since it's the multi-allowed accessory slot.
					if(G.slot != SLOT_ID_TIE)
						var/obj/item/existing = mannequin.get_equipped_item(G.slot)
						if(existing)
							consume(existing, mannequin)
					var/metadata = active_gear_list[thing]
					if(mannequin.equip_to_slot_or_del(G.spawn_item(mannequin, metadata, src), G.slot))
						if(G.slot != SLOT_ID_TIE)
							equipped_slots += G.slot

// A preview request (an edit that changes what the mannequin shows, a tab switch into or out of Loadout, a loadout change) never renders
// inside the request: update_preview_icon_lazy() counts it and schedules one render on a fresh tick with after(src, 0, ...) under one
// key, so every request of a tick (a slider drag, a constraint cascade) is one render, and the act's answer goes out first.
//   1. update_preview_icon() dresses the mannequin and queues an async iconforge render of the four directions (preview_async.dm).
//   2. Its end schedules the data push that carries the frames to the open windows (schedule_data_push()).

/datum/preferences/proc/update_preview_icon_lazy() as null
	preview_requests++
	// Keep the first request's place in the queue during a slow login. The callback reads
	// the current preferences and assigns its generation when it starts. The timer clears
	// its key before running, so later edits still schedule a new generation.
	// An open editor already has a coalescing job on the interactive kernel
	// pass. The ordinary timer queue can lag behind startup work for many seconds.
	if(length(open_tguis))
		cancel_after(src, "preferences_preview_render")
		// Keep cold construction in its own budgeted step. The render
		// reads current settings after construction, never a stale draft.
		if(!mannequin_body && !("preview:render" in catalog_build_queue))
			queue_creator_build("preview:prepare")
		queue_creator_build("preview:render")
		return
	if(after_pending(src, "preferences_preview_render"))
		return
	after(src, 0, TYPE_PROC_REF(/datum/preferences, render_requested_preview), key = "preferences_preview_render")

/// The deferred render of the preview requests of the last tick.
/datum/preferences/proc/render_requested_preview() as null
	update_preview_icon()

/datum/preferences/proc/preference_affects_preview(datum/preference/preference) as num
	if(!preference || preference.savefile_identifier != PREFERENCE_CHARACTER || preference.savefile_key == "bgstate")
		return FALSE
	var/static/list/preview_categories /*: list(text = num) */ = list("appearance" = TRUE, "traits" = TRUE)
	if(preview_categories[preference.get_category(src)])
		return TRUE
	var/static/list/preview_keys /*: list(text = num) */ = list(
		"species" = TRUE,
		"custom_species" = TRUE,
		"custom_base" = TRUE,
		"play_mode" = TRUE,
		"gender" = TRUE,
		"size_multiplier" = TRUE,
		"preview_loadout" = TRUE,
		"preview_job" = TRUE,
		"animations_toggle" = TRUE,
		// The limbs and organs settings carry no tab of their own (the Organs editor writes them), yet the mannequin wears them:
		// an amputated, robotic or restored limb must redraw the preview.
		"body_markings" = TRUE,
		"ear_secondary_colors" = TRUE,
		"organ_data" = TRUE,
		"rlimb_data" = TRUE,
	)
	return preview_keys[preference.savefile_key]

/datum/preferences/proc/update_preview_icon(south_only = FALSE as num) as null
	if(updating_preview_icon)
		return
	var/profile_started = TICK_USAGE_REAL
	updating_preview_icon = TRUE
	previews_rendered++
	log_world("preferences preview rebuild ([client_ckey], south_only=[south_only], render [previews_rendered] for [preview_requests] request(s) this open, limbs=[json_encode(read_preference(/datum/preference/organ_data))], robolimbs=[json_encode(read_preference(/datum/preference/rlimb_data))])")
	try
		render_preview(south_only)
	catch(var/exception/e)
		report_caught_exception(e, "update_preview_icon runtimed")
	updating_preview_icon = FALSE
	set_last_preview_render_ms(TICK_DELTA_TO_MS(TICK_USAGE_REAL - profile_started))
	schedule_data_push()

/datum/preferences/proc/schedule_data_push() as null
	if(data_push_pending)
		return
	data_push_pending = TRUE
	if(length(open_tguis))
		queue_creator_build("preview:push")
		return
	after(src, 0, TYPE_PROC_REF(/datum/preferences, flush_data_push), key = "preferences_data_push")

/// Pushes every open window; new preview frames ride along in each, and are marked sent once all of them had the push.
/datum/preferences/proc/flush_data_push() as null
	data_push_pending = FALSE
	for(var/datum/tgui/window as anything in open_tguis)
		window.send_update()
	if(preview_unsent && length(open_tguis))
		set_preview_unsent(FALSE)

/datum/preferences/proc/schedule_static_push() as null
	// Coalesce editor-catalog invalidations into one update. The next payload
	// includes only active catalogs whose per-window version is stale.
	if(preview_pending)
		return
	preview_pending = TRUE
	after(src, 0, TYPE_PROC_REF(/datum/preferences, flush_static_push), key = "preferences_static_push")

/datum/preferences/proc/flush_static_push() as null
	preview_pending = FALSE
	for(var/datum/tgui/window as anything in open_tguis)
		window.send_update()

/datum/preferences/proc/render_preview(south_only = FALSE as num, prepare_only = FALSE as num) as null
	var/play_mode = read_preference(/datum/preference/text/human/play_mode) || "human"
	if(prepare_only && play_mode != "human")
		return
	if(play_mode == "robot")
		update_robot_preview(south_only)
		return
	if(play_mode == "pai")
		update_pai_preview(south_only)
		return
	var/started = TICK_USAGE_REAL
	var/fresh = isnull(GLOB.mannequins[isnull(client_ckey) ? "NULL" : client_ckey])
	var/mob/living/carbon/human/dummy/mannequin/mannequin = get_mannequin(client_ckey)
	// A new dummy's human parts are already pristine. Never assume this
	// for a reused dummy, even on the same account after reconnecting.
	if(fresh && mannequin.species?.name == SPECIES_HUMAN && mannequin.organs_by_name?[BP_TORSO] && read_preference(/datum/preference/choiced/species) == SPECIES_HUMAN)
		rel_set(src, nameof(mannequin_body), mannequin)
		mannequin_body_key = mannequin_body_key_now()
	if(prepare_only)
		log_world("PREFS_PREPARE: [client_ckey] mannequin fresh=[fresh] ready=[mannequin_body == mannequin] in [round(TICK_USAGE_TO_MS(started), 0.1)] ms")
		return
	if(!mannequin.dna)
		rel_set(mannequin, nameof(mannequin.dna), new /datum/dna(null))
	mannequin.delete_inventory(TRUE)
	var/cleared = TICK_USAGE_REAL
	dress_preview_mob(mannequin, open_category == "loadout")
	var/dressed = TICK_USAGE_REAL
	mannequin.update_transform()
	var/_animations_toggle = read_preference(/datum/preference/toggle/human/animations_toggle)
	mannequin.toggle_tail(setting = _animations_toggle)
	mannequin.toggle_wing(setting = _animations_toggle)
	update_character_previews(mannequin, south_only)
	log_world("PREFS_RENDER: [client_ckey] prepare [round(TICK_DELTA_TO_MS(cleared - started), 0.1)] ms, dress [round(TICK_DELTA_TO_MS(dressed - cleared), 0.1)] ms, submit [round(TICK_USAGE_TO_MS(dressed), 0.1)] ms")

// get_highest_job() moved to
// code/content/client/preferences/types/character/job_priorities.dm. It now
// reads from /datum/preference/job_priorities (one sparse assoc) and respects
// prefer_visitor_role, replacing the bucket-by-department_flag switch that lived here.

/datum/preferences/proc/get_valid_hairstyles(mob/user) as /list /*returns: list(text = text)*/
	var/list/valid_hairstyles /*: list(text = text) */ = list()
	var/pref_species = read_preference(/datum/preference/choiced/species)
	for(var/hairstyle in GLOB.hair_styles_list)
		var/datum/sprite_accessory/S = GLOB.hair_styles_list[hairstyle]
		if(S.name == DEVELOPER_WARNING_NAME)
			continue
		if(!(pref_species in S.species_allowed) && (!read_preference(/datum/preference/text/human/custom_base) || !(read_preference(/datum/preference/text/human/custom_base) in S.species_allowed))) // migrated
			continue
		if(!S.can_be_selected && (!client() || !check_rights_for(client(), R_HOLDER)))
			continue
		if((!S.ckeys_allowed) || (user.ckey in S.ckeys_allowed))
			valid_hairstyles[S.name] = hairstyle

	return valid_hairstyles

/datum/preferences/proc/get_valid_facialhairstyles() as /list /*returns: list(text = /datum/sprite_accessory/facial_hair)*/
	var/list/valid_facialhairstyles /*: list(text = /datum/sprite_accessory/facial_hair) */ = list()
	var/bio_gender = read_preference(/datum/preference/choiced/gender/biological)
	var/pref_species = read_preference(/datum/preference/choiced/species)
	for(var/facialhairstyle in GLOB.facial_hair_styles_list)
		var/datum/sprite_accessory/S = GLOB.facial_hair_styles_list[facialhairstyle]
		if(S.name == DEVELOPER_WARNING_NAME)
			continue
		if(bio_gender == MALE && S.gender == FEMALE)
			continue
		if(bio_gender == FEMALE && S.gender == MALE)
			continue
		if(!(pref_species in S.species_allowed) && (!read_preference(/datum/preference/text/human/custom_base) || !(read_preference(/datum/preference/text/human/custom_base) in S.species_allowed))) // migrated
			continue
		if(!S.can_be_selected && (!client() || !check_rights_for(client(), R_HOLDER)))
			continue

		valid_facialhairstyles[facialhairstyle] = GLOB.facial_hair_styles_list[facialhairstyle]

	return valid_facialhairstyles
