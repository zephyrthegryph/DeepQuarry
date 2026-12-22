// Species picker editor.
//
// Replaces the auto-rendered species dropdown + the separate custom_species
// and custom_base text inputs with a single popup editor. Cards show each
// species' name + sprite thumbnail + a short pitch (first sentence of the
// blurb). Clicking a card selects; a separate "Details" toggle expands the
// full HTML blurb inside the card with internal scroll.
//
// In addition to real /datum/species entries, the picker surfaces two
// synthetic entries — "_robot" and "_pai" — that switch the character
// setup UI into cyborg-mode or pAI-mode by writing /datum/preference/text/
// human/play_mode (which the middleware reads to filter the rest of the UI).
// The underlying /datum/preference/choiced/species pref keeps its real
// organic value so switching back to a human picks up where you left off.
//
// Species the player isn't whitelisted for are filtered out — no point
// showing "you can't play this" cards.
//
// Tagged onto the "identity" / "species" group via _pref_metadata.dm; the
// three underlying organic prefs (species/custom_species/custom_base) and
// play_mode are all hidden from the auto-renderer.

#define PLAY_MODE_ROBOT_KEY "_robot"
#define PLAY_MODE_PAI_KEY   "_pai"

/datum/preference_editor/species_picker
	key = "species_picker"
	category = "identity"
	group = "species"
	sort_order = 5
	display_name = "Species"
	pref_keys = list("species", "custom_species", "custom_base", "play_mode")

/// The wire shape of /datum/preference_editor/species_picker's build_ui_data() (an empty assoc list encodes as [] in JSON).
UI_SCHEMA(pref_editor_species_picker, row(current_species = schema_text(), custom_species = schema_text()))
/// ...and of its build_ui_static_data().
UI_SCHEMA(pref_editor_species_picker_static, row(all_species = map_of(schema_text(), row(name = schema_text(), pitch = schema_text(), blurb = schema_text(), thumb_b64 = nullable(schema_text())))))

/datum/preference_editor/species_picker/build_ui_data(datum/preferences/preferences)
	var/play_mode = preferences.read_preference(/datum/preference/text/human/play_mode) || "human"
	var/current_species
	switch(play_mode)
		if("robot")
			current_species = PLAY_MODE_ROBOT_KEY
		if("pai")
			current_species = PLAY_MODE_PAI_KEY
		else
			current_species = preferences.read_preference(/datum/preference/choiced/species)
			// Legacy "Custom Species" pick — fall back to Human in the UI so
			// the picker doesn't show a missing-species card. The savefile
			// still has the value; next time the user picks something the
			// pref gets overwritten with their new choice.
			if(current_species == SPECIES_CUSTOM)
				current_species = SPECIES_HUMAN
	return list(
		"current_species" = current_species,
		"custom_species" = preferences.read_preference(/datum/preference/text/human/custom_species) || "",
	)

/// First-sentence pitch from a blurb. Splits on the first period+space so we
/// don't split mid-word; falls back to the whole blurb if there's no sentence
/// break in the first ~140 chars.
/proc/species_pitch(text as text) as text
	if(!istext(text))
		return ""
	var/idx = findtext(text, ". ")
	if(idx > 0 && idx <= 140)
		return copytext(text, 1, idx + 1)
	if(length_char(text) <= 140)
		return text
	return copytext_char(text, 1, 138) + "…"

/// Per-species base64 thumbnail cache. A species with a picker icon or icobase "preview" state is filed at world init (pure icon() + icon2base64,
/// milliseconds each). One without needs a mannequin built and rendered (a few hundred ms): those are listed in
/// GLOB.species_preview_slow_pending and built one per step by the creator warm-up job SScharacter_setup starts once every system is
/// ready (creator_warmup_step()), so no player's picker and no answer pays for one.
GLOBAL_LIST_EMPTY(species_preview_cache) /* ALLOW(cache): prewarmed preview store with synthetic keys written from several places */ //: list(text = num|text)

/// The species whose thumbnail needs a mannequin, waiting for the creator warm-up job.
GLOBAL_LIST_EMPTY(species_preview_slow_pending) //: list(text)

GLOBAL_VAR_INIT(species_preview_cache_warm_init, warm_species_preview_cache()) //: num
GLOBAL_PROTECT(species_preview_cache_warm_init)

/proc/warm_species_preview_cache() as num
	. = TRUE
	for(var/species_name in GLOB.playable_species)
		var/datum/species/S = GLOB.all_species[species_name]
		if(!S || species_name == SPECIES_CUSTOM)
			continue
		if(S.picker_icon || icon_exists(S.icobase, "preview"))
			species_preview_b64(S)
		else
			LAZYOR(GLOB.species_preview_slow_pending, species_name)
	// Synthetic Robot / pAI entries share the same cache so the picker can
	// render them through the same <img data:...> path as real species.
	if(GLOB.species_preview_cache["__robot__"] && GLOB.species_preview_cache["__pai__"])
		return .
	var/icon/r = icon('icons/mob/robot/default.dmi', "default", dir = SOUTH, frame = 1, moving = FALSE)
	GLOB.species_preview_cache["__robot__"] = icon2base64(r)
	var/icon/p = icon('icons/mob/pai.dmi', "pai-repairbot", dir = SOUTH, frame = 1, moving = FALSE)
	GLOB.species_preview_cache["__pai__"] = icon2base64(p)

/// A client is joining now (its login checks are outstanding): the background thumbnail builds wait.
/proc/species_preview_someone_joining() as num
	for(var/client/C as anything in GLOB.clients)
		if(C.login_pending)
			return TRUE
	return FALSE

/// The thumbnail a catalog may show now: the cached one, or one from a "preview" state (milliseconds). Never a mannequin build: a species
/// that needs one shows none until the warm-up job (or its portrait landing) files it, and every picker is pushed it then.
/proc/species_preview_if_cheap(datum/species/S) as num|text
	if(!istype(S))
		return null
	if(GLOB.species_preview_cache[S.name])
		return GLOB.species_preview_cache[S.name]
	if(S.picker_icon || icon_exists(S.icobase, "preview"))
		return species_preview_b64(S)
	var/asked_at = GLOB.species_preview_waits[S.name]
	if(!asked_at || TIME_NOW(CLOCK_WORLD) - asked_at >= 15 SECONDS)
		LAZYOR(GLOB.species_preview_slow_pending, S.name)
		SScharacter_setup.request_species_thumbnail(S.name)
	return null

/// Species thumbnails rendering in the portrait cache: species name -> when it was asked for (a render that never landed is asked again).
GLOBAL_LIST_EMPTY(species_preview_waits) //: list(text = null|num)
/// The species prototype lives for the whole round. Address the callback to it
/// directly, independent of the temporary mannequin's appearance reference.
/datum/species/proc/picker_portrait_ready(datum/portrait/P) as null
	GLOB.species_preview_waits[name] = null
	GLOB.species_preview_cache[name] = P.b64
	log_world("SPECIES_THUMB filed the [name] thumbnail from portrait [P.key || "(uncached)"]")
	publish_species_thumbnails()

/proc/publish_species_thumbnails() as null
	var/datum/preference_editor/editor = GLOB.preference_editors_by_key["species_picker"]
	if(!editor)
		return
	for(var/ckey in GLOB.preferences_datums)
		var/datum/preferences/prefs = GLOB.preferences_datums[ckey]
		if(!prefs)
			continue
		LAZYREMOVE(prefs.editor_static_cache, editor.key)
		LAZYINITLIST(prefs.editor_static_versions)
		prefs.editor_static_versions[editor.key] = (prefs.editor_static_versions[editor.key] || 1) + 1
		// A thumbnail can land while another tab owns the window. Refresh
		// the player's catalog even if the identity tab isn't being emitted.
		if(length(prefs.open_tguis))
			prefs.start_catalog_build(editor)
		else
			prefs.schedule_static_push()

/proc/species_preview_b64(datum/species/S) as num|text
	if(!istype(S))
		return null
	if(GLOB.species_preview_cache[S.name])
		return GLOB.species_preview_cache[S.name]
	var/asked_at = GLOB.species_preview_waits[S.name]
	if(asked_at && TIME_NOW(CLOCK_WORLD) - asked_at < 15 SECONDS)
		return null // rendering: the waiter files it and pushes the pickers (a render that never landed is asked again after 15 s)
	var/icon/result_icon
	// Fast path: species's icobase has a "preview" state. Pure icon flatten.
	if(S.picker_icon)
		result_icon = icon(S.picker_icon)
	else if(icon_exists(S.icobase, "preview"))
		result_icon = icon(S.icobase, "preview", dir = SOUTH, frame = 1, moving = FALSE)
	else
		// Slow path for species without a "preview" state: a throwaway mannequin in null-space wears the species, and
		// the shared portrait cache renders it off the tick (the translation reads the look now; the mannequin goes at once). The picker
		// shows no thumbnail until it lands, then every open picker gets it (picker_portrait_ready).
		try
			var/mob/living/carbon/human/dummy/mannequin/M = new(null)
			rel_set(M, nameof(M.dna), new /datum/dna(null))
			M.set_species(S.name)
			draw_now(M)
			GLOB.species_preview_waits[S.name] = TIME_NOW(CLOCK_WORLD)
			var/datum/portrait/P = portrait_request(M, SOUTH, S, TYPE_PROC_REF(/datum/species, picker_portrait_ready))
			log_world("SPECIES_THUMB requested [S.name] ([P?.b64 ? "cached" : "queued"])")
			spent(M)
			if(!P?.b64)
				return null
			GLOB.species_preview_waits[S.name] = null
			GLOB.species_preview_cache[S.name] = P.b64
			return P.b64
		catch(var/exception/e)
			report_caught_exception(e, "species_preview_b64 slow path failed for [S.name]")
			return null
	if(!result_icon)
		return null
	var/result = icon2base64(result_icon)
	GLOB.species_preview_cache[S.name] = result
	return result

/// The list hides species the player is not whitelisted for: per player.
/datum/preference_editor/species_picker/static_cache_key(datum/preferences/preferences)
	return null

/datum/preference_editor/species_picker/build_ui_static_data(datum/preferences/preferences)
	var/list/all_species /*: list(text = list(text = null|num|text)|list(text = num|text)) */ = list()
	var/client/C = preferences.client()
	for(var/species_name in GLOB.playable_species)
		var/datum/species/S = GLOB.all_species[species_name]
		if(!S)
			continue
		// "Custom Species" is a placeholder species that exists for the
		// custom_species/custom_base override system, not a thing players
		// pick directly. The display-name override is now a plain inline
		// text input on the species picker trigger (see SpeciesPicker.tsx),
		// available for every species, so this entry is just confusing.
		if(species_name == SPECIES_CUSTOM)
			continue
		// Drop species the player isn't whitelisted for. alien_whitelist_refusal
		// is a guard for admin-only / role-specific species; surfacing those
		// in the picker just teases the player with an unreachable option.
		if(C && alien_whitelist_refusal(C, S))
			continue
		all_species[species_name] = list(
			"name" = S.name,
			"pitch" = species_pitch(S.blurb),
			"blurb" = S.blurb,
			"thumb_b64" = species_preview_if_cheap(S),
		)
	// Synthetic entries — not in GLOB.playable_species. Pin them so the
	// player can flip the character setup UI into cyborg / pAI mode through
	// the same picker. Keys are leading-underscore so they can't collide
	// with a real species name.
	all_species[PLAY_MODE_ROBOT_KEY] = list(
		"name" = "Robot",
		"pitch" = "A cyborg chassis with a positronic mind.",
		"blurb" = "A cyborg chassis with a positronic mind. Pick a module + chassis in the Chassis group; skips the post-spawn module popup.",
		"thumb_b64" = GLOB.species_preview_cache["__robot__"],
	)
	all_species[PLAY_MODE_PAI_KEY] = list(
		"name" = "pAI",
		"pitch" = "A personal AI bound to a portable card.",
		"blurb" = "A personal AI — a portable holographic companion bound to a card. Configure your card details on the Identity tab.",
		"thumb_b64" = GLOB.species_preview_cache["__pai__"],
	)
	return list(
		"all_species" = all_species,
	)

/datum/preference_editor/species_picker/proc/ui_act_set_species(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	var/value = params["value"]
	if(value == PLAY_MODE_ROBOT_KEY)
		preferences.update_preference_by_type(/datum/preference/text/human/play_mode, "robot")
		// Auto-bump the Cyborg job to high priority. Without this, picking
		// "Robot" in the species picker only flipped UI flags — the player
		// would still spawn as whatever organic job their priorities pointed
		// at (usually Intern → human). The player can still demote Cyborg
		// back down via the Jobs tab if they wanted a non-roundstart cyborg
		// flow (e.g. wait for a posibrain shell).
		preferences.set_job_priority(JOB_CYBORG, "high")
		return PREF_UPDATE_ACCEPTED
	if(value == PLAY_MODE_PAI_KEY)
		preferences.update_preference_by_type(/datum/preference/text/human/play_mode, "pai")
		// pAIs aren't roundstart — clear any Cyborg priority that the
		// player set previously when in robot mode. Other organic job
		// priorities are left alone so switching back to a human picks
		// up where they left off.
		preferences.set_job_priority(JOB_CYBORG, "off")
		return PREF_UPDATE_ACCEPTED
	if(!(value in GLOB.playable_species))
		return PREF_UPDATE_REJECTED
	preferences.update_preference_by_type(/datum/preference/text/human/play_mode, "human")
	preferences.update_preference_by_type(/datum/preference/choiced/species, value)
	// Clear Cyborg priority when switching back to an organic species so
	// the player doesn't accidentally spawn as a cyborg with a human
	// appearance just because Robot was selected earlier in the session.
	preferences.set_job_priority(JOB_CYBORG, "off")
	return PREF_UPDATE_ACCEPTED

/datum/preference_editor/species_picker/proc/ui_act_set_custom_species(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	// Plain display-name override — applies on top of whatever species
	// the player picked. custom_base (sprite override) is no longer
	// exposed; players who want a different sprite pick a different
	// species.
	preferences.update_preference_by_type(/datum/preference/text/human/custom_species, params["value"] || "")
	return PREF_UPDATE_ACCEPTED

#undef PLAY_MODE_ROBOT_KEY
#undef PLAY_MODE_PAI_KEY

/// /datum/preference_editor/species_picker's actions (the character setup window's "editor_action" messages): each one's arguments go through their schemas first.
/datum/preference_editor/species_picker/handle_action(datum/preferences/preferences, action as text, list/params /*: list(text = json) */, mob/user)
	var/list/typed
	switch(action)
		if("set_species")
			typed = payload_args(src, params, list("value" = null))
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_set_species(user, typed, preferences, null, action)
		if("set_custom_species")
			typed = payload_args(src, params, list("value" = null))
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_set_custom_species(user, typed, preferences, null, action)
	return ..()
