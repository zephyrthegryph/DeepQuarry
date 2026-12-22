// Character setup UI middleware. Walks the /datum/preference registry, groups by
// category + group, and assembles the JSON payload the new TGUI window consumes.
//
// Replaced the old bay_adapter middleware and /datum/category_item/player_setup_item
// framework entirely. All slot/persistence actions (load, save, reload, resetslot,
// copy, refresh_character_preview, cycle_background) are now handled
// directly in tgui_act on /datum/preferences.

/datum/preference_middleware/character_setup
	key = "character_setup"

// explicit category order so the top-tab buttons don't dance every refresh.
// Categories not listed here fall to the end in alphabetical order. Names must match the
// `category` field tag_pref writes onto singletons (see _pref_metadata.dm). The tabs a
// player opens on every new character come first (Identity, Looks, Loadout, Jobs).
GLOBAL_LIST_INIT(category_order, list( //: list(text)
	"identity",
	"appearance",
	"loadout",
	"occupation",
	"traits",
	"mind_body",
	"factions",
	"preferences",
	"bellies",
))

/// Tabs the window does not offer for now. Their prefs, editors and saved data are untouched: removing a name here brings the tab back.
GLOBAL_LIST_INIT(character_hidden_categories, list( //: list(text)
	"mind_body",
))

// play-mode filter lists.
//
// /datum/preference/text/human/play_mode is one of "human" (default), "robot",
// or "pai" — set by the SpeciesPicker editor when the player selects the
// synthetic "Robot" / "pAI" entries. The middleware filters out groups/keys
// that don't apply to the selected mode:
//   - robot: drop organic-body customization (hair, eyes, skin, tail, wings,
//            blood, markings, organs), drop mind/body/vore/loadout/traits.
//   - pai:   drop everything physical — pAI is a holopad, no body customization
//            at all. Pref names + a slim flavor block is all that matters.
//   - human: drop the chassis group (cyborg-only).

GLOBAL_LIST_INIT(robot_mode_hidden_categories, list( //: list(text)
	"mind_body",
	"loadout",
	"traits",
	"appearance",  // A chassis look has no body to customise; the chassis itself is picked on Identity, under the species.
	"occupation",  // Cyborg job is auto-set when picking Robot species; no need to surface the job priority editor.
))

GLOBAL_LIST_INIT(robot_mode_hidden_groups, list( //: list(text)
	"size",     // was the size_voice tab, hidden for cyborgs; now Identity sections
	"voice",
	"hair",
	"ears",
	"tail",
	"wings",
	"blood",
	"markings",
	"organs",
	"body",     // All body-group prefs (skin_color, eyes_color, digitigrade, synth_color/markings) are organic-only.
	"palette",  // The five named colours link organic colour fields; a chassis look has none, so the palette is not offered.
	"preview",  // Animations toggle / preview_loadout / preview_job don't apply to chassis-sprite previews.
	"nif",      // Cyborgs don't have NIFs (those are neural interfaces for organic brains).
	"pai",      // Cyborgs aren't pAIs.
	"shadekin", // Flicker settings seed the Shadekin panel of an organic body.
	"demographics",  // Age / bday is meaningless for cyborgs.
	"background",    // Birthplace, citizenship, religion etc. don't apply to a cyborg in chargen.
	"records",       // Medical/security records are for organic chars.
	"directory",     // Directory tags — out-of-character for a chassis pick.
	"roleplay",      // Ignore-shoes RP flavor that doesn't apply to a fresh cyborg.
	// flavor group stays visible — FlavorTextEditor switches to robot flavor inputs in robot mode.
))

GLOBAL_LIST_INIT(robot_mode_hidden_pref_keys, list( //: list(text = num)
	"skin_color"     = TRUE,
	"eyes_color"     = TRUE,
	"digitigrade"    = TRUE,
))

// pAI: holopad with no body. Strip everything physical and most stat configuration.
GLOBAL_LIST_INIT(pai_mode_hidden_categories, list( //: list(text)
	"appearance",
	"bellies",  // A pAI card has no body to hold bellies.
	"mind_body",
	"loadout",
	"traits",
	"occupation",
))

GLOBAL_LIST_INIT(pai_mode_hidden_groups, list( //: list(text)
	"size",     // was the size_voice tab, hidden for pAIs; now Identity sections
	"voice",
	"chassis",
	"hair",
	"ears",
	"tail",
	"wings",
	"blood",
	"markings",
	"organs",
	"body",
	"demographics",
	"background",
	"speech_verbs",
	"spawn",
	"records",       // Medical/security records — pAIs aren't on the station roster.
	"backup",        // Body resleeve / mind scan — pAIs don't have bodies.
	"borg",          // Borg petting — pAIs aren't cyborgs.
	"taste_smell",   // What a body tastes and smells like.
	"nif",           // pAIs don't have neural interfaces.
	"directory",     // Vore directory — pAIs aren't on it.
	"shadekin",      // Flicker settings seed the Shadekin panel of a body.
	"roleplay",      // RP flavor tied to physical bodies.
))

GLOBAL_LIST_INIT(pai_mode_hidden_pref_keys, list( //: list(text = num)
	"skin_color"     = TRUE,
	"eyes_color"     = TRUE,
	"digitigrade"    = TRUE,
))

GLOBAL_LIST_INIT(human_mode_hidden_groups, list( //: list(text)
	"chassis",  // Cyborg chassis editor — humans don't have one.
	"borg",     // Borg petting — only a cyborg character has it.
	"pai",      // pAI card config — humans aren't pAIs.
))

// Nothing pref-level is hidden in human mode at the moment — the chassis
// group filter (above) already takes care of the cyborg-only editor.
GLOBAL_LIST_INIT(human_mode_hidden_pref_keys, list( //: list(text)
))

/// TRUE when the play mode takes this category, group or preference key off the pages ("pai": everything physical; "robot": the
/// organic body; "human": the chassis and pAI card). One predicate for the pages and the tab index, so they cannot disagree.
/proc/character_mode_hides(play_mode as text, category as text, group as text, savefile_key as text) as num|text
	switch(play_mode)
		if("pai")
			return (category in GLOB.pai_mode_hidden_categories) || (group && (group in GLOB.pai_mode_hidden_groups)) || (savefile_key && GLOB.pai_mode_hidden_pref_keys[savefile_key])
		if("robot")
			return (category in GLOB.robot_mode_hidden_categories) || (group && (group in GLOB.robot_mode_hidden_groups)) || (savefile_key && GLOB.robot_mode_hidden_pref_keys[savefile_key])
	return (group && (group in GLOB.human_mode_hidden_groups)) || (savefile_key && GLOB.human_mode_hidden_pref_keys[savefile_key])

/// The page category `pref` shows on for this player, or null when it has no widget on any page: not a character setting, hidden (for
/// this player: a Shadekin flicker setting without a Shadekin species), managed state, a tab not offered, or gated off by the play mode.
/proc/character_pref_page_category(datum/preference/pref, datum/preferences/prefs, play_mode as text) as text
	if(pref.savefile_identifier != PREFERENCE_CHARACTER)
		return null
	if(pref.get_widget(prefs) == PREF_WIDGET_HIDDEN)
		return null
	var/cat = pref.get_category(prefs) || "misc"
	// Manually rendered prefs belong to an editor; non-contextual ones are managed state (max_traits, starting_trait_points).
	if(cat == PREFERENCE_CATEGORY_MANUALLY_RENDERED || cat == PREFERENCE_CATEGORY_NON_CONTEXTUAL || (cat in GLOB.character_hidden_categories))
		return null
	if(character_mode_hides(play_mode, cat, pref.get_group(prefs), pref.savefile_key))
		return null
	return cat

/// TRUE when `editor` is on a page in this play mode. The species picker always is: it is the way back from robot or pAI mode.
/proc/character_editor_shown(datum/preference_editor/editor, play_mode) as num
	if(editor.hidden || (editor.category in GLOB.character_hidden_categories))
		return FALSE
	if(editor.key == "species_picker")
		return TRUE
	return !character_mode_hides(play_mode, editor.category, editor.group, null)

/// The tabs of the character setup for this play mode (and this player's settings, when `prefs` is given): exactly the categories the page
/// builder returns a visible item for, in tab order. Without prefs the answer is cached per mode (the player-free view the tests read).
/proc/character_category_index(play_mode as text, datum/preferences/prefs) as /list /*returns: list(null|text)*/
	var/static/list/index_by_mode = list()
	if(!prefs && islist(index_by_mode[play_mode]))
		var/list/cached_index = index_by_mode[play_mode]
		return cached_index.Copy()
	var/list/result = list()
	for(var/list/page as anything in character_category_structure(prefs, play_mode, null, FALSE))
		result += page["category"]
	if(!prefs)
		index_by_mode[play_mode] = result.Copy()
	return result

// Reverse-index of editor.static_invalidator_keys: maps a pref
// savefile_key → list(/datum/preference_editor) that should be rebuilt when
// that key changes. Built once at world init from the editors' declarations
// (see /datum/preference_editor.static_invalidator_keys). update_preference
// uses this to do PER-EDITOR cache invalidation instead of nuking the entire
// cache when a structural pref flips — species changes used to invalidate
// every catalog (markings + hair + trait + mind_body + loadout, ~2s rebuild
// total) when only loadout actually depended on species.
GLOBAL_LIST_INIT(editor_static_invalidators_by_key, build_editor_static_invalidator_index()) //: list(text = list(/datum/preference_editor))

/proc/build_editor_static_invalidator_index() as /list /*returns: list(text = list(/datum/preference_editor))*/
	. = list()
	// Globals initialise in compile order and this file comes first: the index was built from a null list, so it stayed empty and a change never invalidated an editor.
	if(!GLOB.preference_editors)
		GLOB.preference_editors = init_preference_editors()
	for(var/datum/preference_editor/editor as anything in GLOB.preference_editors)
		if(!islist(editor.static_invalidator_keys))
			continue
		for(var/k in editor.static_invalidator_keys)
			LAZYADD(.[k], editor)

/// Groups sharing one section in the editor: gating still reads the real group (robots and pAIs lose demographics, not the name), the page shows the merged one.
GLOBAL_LIST_INIT(group_display_merge, list("gender" = "name", "demographics" = "name", "spawn" = "name", "taste_smell" = "speech_verbs")) //: list(text = text)

// Explicit per-category group order. Groups within a category render in
// this order in the React grid; groups not listed fall to the end alphabetically.
// Without this, group order followed first-encounter of GLOB.preference_entries
// which is type-registration order (not file order), so "Name" wasn't reliably
// first in Identity even though the metadata file lists it first.
GLOBAL_LIST_INIT(group_order, list( //: list(text = list(text))
	"identity"    = list("name", "species", "blood", "chassis", "pai", "language", "background", "speech_verbs", "voice", "size", "flavor", "records", "ooc_notes", "directory"),
	"appearance"  = list("palette", "body", "hair", "ears", "tail", "wings", "markings", "organs", "shadekin", "preview"),
	"loadout"     = list("gear", "sensors", "nif"), // the slots (the loadout editor), then the suit sensors, then the NIF
	"preferences" = list("", "backup"),
))

/datum/preference_middleware/character_setup/proc/build_category_structure(category_filter as text, include_details = TRUE as num) as /list /*returns: list(record(category = text|null, groups = list(record(group = text, items = list(list(text = json)), sort_priority = num|null))))*/
	return character_category_structure(preferences(), preferences().read_preference(/datum/preference/text/human/play_mode) || "human", category_filter, include_details)

/// The character setup pages: each category has groups, each group widget items (auto-rendered) and editor items (a registered editor).
/// What is on a page is decided by character_pref_page_category() and character_editor_shown(), the same predicates the tab index is
/// built from (character_category_index()), so a listed tab always has a page. `prefs` may be null (the player-free view).
/proc/character_category_structure(datum/preferences/prefs, play_mode as text, category_filter as text, include_details = TRUE as num) as /list /*returns: list(record(category = text|null, groups = list(record(group = text, items = list(list(text = json)), sort_priority = num|null))))*/
	var/list/categories_data /*: list(record(category = text|null, groups = list(record(group = text, items = list(list(text = json)), sort_priority = num|null)))) */ = list()
	var/list/categories_by_name /*: list(text = record(category = text|null, groups = list(record(group = text, items = list(list(text = json)), sort_priority = num|null)))) */ = list() // name -> categories_data entry, for ordering

	for(var/pref_type in GLOB.preference_entries)
		var/datum/preference/pref = GLOB.preference_entries[pref_type]
		var/category_name = character_pref_page_category(pref, prefs, play_mode)
		if(!category_name)
			continue
		if(category_filter && category_name != category_filter)
			continue
		var/widget_hint = pref.get_widget(prefs)
		var/group_name = pref.get_group(prefs) || ""

		var/list/category_entry /*: record(category = text|null, groups = list(record(group = text, items = list(list(text = json)), sort_priority = num|null))) */ = categories_by_name[category_name]
		if(!category_entry)
			category_entry = list("category" = category_name, "groups" = list())
			categories_by_name[category_name] = category_entry
			categories_data += list(category_entry)

		group_name = GLOB.group_display_merge[group_name] || group_name
		var/list/groups = category_entry["groups"]
		var/list/group_entry
		for(var/list/g as anything in groups)
			if(g["group"] == group_name)
				group_entry = g
				break
		if(!group_entry)
			group_entry = list("group" = group_name, "items" = list())
			groups += list(group_entry)

		var/list/widget_payload = list(
			"type" = "widget",
			"key" = pref.savefile_key,
			"label" = pref.display_label,
			"widget" = widget_hint,
			"props" = include_details ? pref.get_widget_props(prefs) : list(),
		)
		if(include_details)
			var/list/choices = pref.get_pref_choices(prefs)
			if(choices)
				widget_payload["choices"] = choices
			var/list/thumbnails = pref.get_pref_thumbnails(prefs)
			if(thumbnails)
				widget_payload["thumbnails"] = thumbnails

		group_entry["items"] += list(widget_payload)

	// Mix editors into their categories/groups.
	for(var/datum/preference_editor/editor as anything in GLOB.preference_editors)
		if(!character_editor_shown(editor, play_mode))
			continue
		if(category_filter && editor.category != category_filter)
			continue
		var/list/category_entry /*: record(category = text|null, groups = list(record(group = text, items = list(list(text = json)), sort_priority = num|null))) */ = categories_by_name[editor.category]
		if(!category_entry)
			category_entry = list("category" = editor.category, "groups" = list())
			categories_by_name[editor.category] = category_entry
			categories_data += list(category_entry)

		var/editor_group = GLOB.group_display_merge[editor.group] || editor.group || ""
		var/list/groups = category_entry["groups"]
		var/list/group_entry
		for(var/list/g as anything in groups)
			if(g["group"] == editor_group)
				group_entry = g
				break
		if(!group_entry)
			group_entry = list("group" = editor_group, "items" = list())
			groups += list(group_entry)

		group_entry["items"] += list(list(
			"type" = "editor",
			"key" = editor.key,
			"sort_order" = editor.sort_order,
			"display_name" = editor.display_name,
		))

	// drop categories whose only contents are empty groups (every pref/editor is
	// HIDDEN or the category had only hidden composite items). Prevents the top tabs from
	// rendering "Occupation" / "Persistence" buttons that open to a blank page.
	var/list/non_empty /*: list(record(category = text|null, groups = list(record(group = text, items = list(list(text = json)), sort_priority = num|null)))) */ = list()
	for(var/list/cat /*: record(category = text|null, groups = list(record(group = text, items = list(list(text = json)), sort_priority = num|null))) */ as anything in categories_data)
		var/has_items = FALSE
		for(var/list/grp /*: record(group = text, items = list(list(text = json)), sort_priority = num|null) */ as anything in cat["groups"])
			if(length(grp["items"]))
				has_items = TRUE
				break
		if(has_items)
			non_empty += list(cat)
	categories_data = non_empty

	// sort categories by explicit order then alphabetical so the top tabs are
	// stable across refreshes (previously order was first-encounter while iterating
	// preference_entries, which let new entries shove existing tabs around).
	sortTim(categories_data, GLOBAL_PROC_REF(cmp_category_entries))

	// sort groups WITHIN each category by GLOB.group_order. Without
	// this, "Identity" would render whichever group was hit first by the
	// preference_entries iteration, which made "name" fall below "gender" or
	// "species" depending on registration order. sortTim's comparator can't
	// capture state, so we pre-stamp each group with a sort_priority based on
	// its position in group_order and sort by that.
	for(var/list/cat /*: record(category = text|null, groups = list(record(group = text, items = list(list(text = json)), sort_priority = num|null))) */ as anything in categories_data)
		var/list/category_order /*: list(text) */ = GLOB.group_order[cat["category"]]
		if(islist(category_order) && length(cat["groups"]) > 1)
			for(var/list/group /*: record(group = text, items = list(list(text = json)), sort_priority = num|null) */ as anything in cat["groups"])
				var/idx = category_order.Find(group["group"])
				group["sort_priority"] = idx ? idx : 999
			sortTim(cat["groups"], GLOBAL_PROC_REF(cmp_group_by_sort_priority))

	return categories_data

/datum/preference_middleware/character_setup/proc/ensure_category_cache(category_key as text) as null
	var/datum/preferences/prefs_datum = preferences()
	if(!islist(prefs_datum.category_static_cache))
		prefs_datum.category_static_cache = list()
	if(!islist(prefs_datum.category_index))
		var/play_mode = prefs_datum.read_preference(/datum/preference/text/human/play_mode) || "human"
		prefs_datum.category_index = character_category_index(play_mode, prefs_datum)
	if(!category_key || (category_key in prefs_datum.category_static_cache))
		return
	prefs_datum.build_tab_page(category_key)

/// Builds and caches one tab's page (its structure without values or editor data; category_values() and the editors fill those per answer).
/datum/preferences/proc/build_tab_page(category_key as text) as null
	var/page_started = TICK_USAGE_REAL
	var/play_mode = read_preference(/datum/preference/text/human/play_mode) || "human"
	var/list/categories_data /*: list(record(category = text|null, groups = list(record(group = text, items = list(list(text = json)), sort_priority = num|null)))) */ = character_category_structure(src, play_mode, category_key, TRUE)
	if(!catalog_step_running)
		creator_pages_built_inline++
		log_world("PREFS_PAGE: [client_ckey]'s [category_key] page built inline (outside the page job) in [round(TICK_DELTA_TO_MS(TICK_USAGE_REAL - page_started), 0.1)] ms")
	if(!islist(category_static_cache))
		category_static_cache = list()
	for(var/list/category /*: record(category = text|null, groups = list(record(group = text, items = list(list(text = json)), sort_priority = num|null))) */ as anything in categories_data)
		for(var/list/group /*: record(group = text, items = list(list(text = json)), sort_priority = num|null) */ as anything in category["groups"])
			for(var/list/item /*: list(text = json) */ as anything in group["items"])
				if(item["type"] == "widget")
					item -= "value"
				else if(item["type"] == "editor")
					item -= "data"
		var/built_category_key = category["category"]
		category_static_cache[built_category_key] = category

/// The version of an editor's catalog. A shared catalog's version is its cache key (equal keys = equal payloads, so
/// a slot load or an unrelated edit resends nothing); a per-player one counts its rebuilds.
/datum/preference_middleware/character_setup/proc/editor_version(editor_key as text) as num|text
	var/datum/preference_editor/editor = GLOB.preference_editors_by_key[editor_key]
	var/shared_key = editor?.static_cache_key(preferences())
	if(!isnull(shared_key))
		return "s:[shared_key]"
	var/datum/preferences/prefs_datum = preferences()
	LAZYINITLIST(prefs_datum.editor_static_versions)
	if(!prefs_datum.editor_static_versions[editor_key])
		prefs_datum.editor_static_versions[editor_key] = 1
	return prefs_datum.editor_static_versions[editor_key]

/// Widget values of one cached category, added to `into`.
/datum/preference_middleware/character_setup/proc/category_values(category_key /*: text */, list/into) as null
	var/list/category = preferences().category_static_cache?[category_key]
	for(var/list/group as anything in category?["groups"])
		for(var/list/item as anything in group["items"])
			if(item["type"] != "widget")
				continue
			var/datum/preference/pref = GLOB.preference_entries_by_key[item["key"]]
			if(pref)
				into[pref.savefile_key] = preferences().read_preference(pref.type)

/datum/preferences/proc/invalidate_category_cache() as null
	category_static_cache = null
	category_index = null
	category_structure_version++

/datum/preferences/proc/invalidate_all_catalogs() as null
	editor_static_cache = null
	LAZYINITLIST(editor_static_versions)
	for(var/datum/preference_editor/editor as anything in GLOB.preference_editors)
		if(editor.hidden)
			continue
		editor_static_versions[editor.key] = (editor_static_versions[editor.key] || 1) + 1
	note_editor_data_changed()
	invalidate_category_cache()

/// Something an editor's data may read changed (a setting, an editor action, a slot load): the next answer that carries an editor's tab
/// builds its data again. Answers in between (preview pushes, catalog pushes) reuse what the window already holds.
/datum/preferences/proc/note_editor_data_changed(preference_type /*: path */ = null, edited_key /*: text */ = null) as null
	// Drop only answers that read this key, including indirect reads through
	// a palette link, role lookup or constraint. A slot change drops everything.
	for(var/window_id in window_editor_data_versions)
		var/list/sent = window_editor_data_versions[window_id]
		if(!preference_type && !edited_key)
			sent.Cut()
		else if(edited_key)
			sent -= edited_key
		else
			for(var/key in sent.Copy())
				var/list/reads = sent[key]
				if(reads?[preference_type])
					sent -= key
	set_editor_data_version(editor_data_version + 1)

/datum/preference_middleware/character_setup/get_ui_data(mob/user, output_window_id as text, full = FALSE as num)
	var/list/data = ..()

	if(preferences().current_window != PREFERENCE_TAB_CHARACTER_PREFERENCES)
		return data

	var/catalog_started = TICK_USAGE_REAL
	var/datum/preferences/prefs_datum = preferences()
	prefs_datum.creator_answers_sent++
	var/play_mode = prefs_datum.read_preference(/datum/preference/text/human/play_mode) || "human"
	var/window_id = output_window_id || "unpooled"
	// A pooled shell may have an empty document even when its id is unchanged.
	if(full)
		if(prefs_datum.window_category_versions)
			prefs_datum.window_category_versions -= window_id
		if(prefs_datum.window_editor_versions)
			prefs_datum.window_editor_versions -= window_id
		if(prefs_datum.window_editor_data_versions)
			prefs_datum.remove_window_editor_data_versions(window_id)
	var/structure_started = TICK_USAGE_REAL
	ensure_category_cache()
	// Every tab's page is built in the background job (the open one is built here if the job has not reached it yet).
	prefs_datum.start_page_builds()
	// Tabs this window asked for that have no page (a tab gone with a play-mode or species change, or one an old client still lists): the
	// answer names them, and the window drops them instead of asking again.
	var/list/gone = list()
	var/list/asked_gone /*: list(json) */ = prefs_datum.gone_by_window?[window_id]
	if(asked_gone)
		gone |= asked_gone
		if(prefs_datum.gone_by_window)
			prefs_datum.gone_by_window -= window_id
	if(!(prefs_datum.open_category in prefs_datum.category_index))
		if(prefs_datum.open_category)
			gone |= prefs_datum.open_category
		prefs_datum.open_category = prefs_datum.category_index?[1]
	ensure_category_cache(prefs_datum.open_category)

	data["catalog_cache_key"] = "[REF(prefs_datum)]-[prefs_datum.default_slot]"
	data["open_category"] = prefs_datum.open_category
	data["category_index"] = prefs_datum.category_index
	data["structure_version"] = prefs_datum.category_structure_version

	// Catalogs ship once the window has asked for them (a tab switch or the prefetch); the very first
	// payload of an open stays small so the window appears at once.
	var/force_catalogs = !!prefs_datum.force_catalogs_by_window?[window_id]
	if(force_catalogs)
		if(prefs_datum.force_catalogs_by_window)
			prefs_datum.force_catalogs_by_window -= window_id
	// The prefetch: one other tab's structure, values, editor data and catalogs per request (the window asks for the
	// tabs in turn, so no single answer is huge), so later switches render from the client's cache.
	var/list/prefetch /*: list(json) */ = prefs_datum.prefetch_by_window?[window_id]
	if(prefetch)
		if(prefs_datum.prefetch_by_window)
			prefs_datum.prefetch_by_window -= window_id
		force_catalogs = TRUE
	var/list/categories_to_send = list(prefs_datum.open_category)
	for(var/category_key in prefetch)
		if(!(category_key in prefs_datum.category_index))
			gone |= category_key
			continue
		ensure_category_cache(category_key)
		categories_to_send |= category_key

	LAZYINITLIST(prefs_datum.window_category_versions)
	if(!islist(prefs_datum.window_category_versions[window_id]))
		prefs_datum.window_category_versions[window_id] = list()
	var/list/window_category_versions = prefs_datum.window_category_versions[window_id]
	var/list/category_patch = list()
	for(var/category_key in categories_to_send.Copy())
		if(!prefs_datum.category_static_cache[category_key])
			// The index is built from the page builder, so this means the two disagree: logged, and the window told the tab is gone.
			log_world("PREFS_UI: tab [category_key] has no structure for [prefs_datum.client()?.ckey] (the window would wait on it); index [english_list(prefs_datum.category_index)]")
			gone |= category_key
			categories_to_send -= category_key
			continue
		if(window_category_versions[category_key] == prefs_datum.category_structure_version)
			continue
		category_patch[category_key] = prefs_datum.category_static_cache[category_key]
		window_category_versions[category_key] = prefs_datum.category_structure_version
	if(length(category_patch))
		data["category_patch"] = category_patch
	var/structure_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - structure_started)
	var/values_started = TICK_USAGE_REAL
	data["gone_categories"] = gone
	if(length(gone))
		log_world("PREFS_UI: told [prefs_datum.client()?.ckey]'s window [window_id] that tab(s) [english_list(gone)] have no page; index [english_list(prefs_datum.category_index)]")

	// Values are small and allow a cached category to display current state
	// immediately. Editor state and catalogs are restricted to the active
	// category (every category once, on the prefetch) so unopened tabs cost nothing.
	var/list/widget_values = list()
	for(var/category_key in categories_to_send)
		category_values(category_key, widget_values)
	data["current_values"] = widget_values
	// Every linkable field sent gets an entry ("" = its own colour): the window merges this over what it has.
	var/list/color_links = list()
	for(var/value_key in widget_values)
		var/datum/preference/color/color_pref = GLOB.preference_entries_by_key[value_key]
		if(istype(color_pref) && color_pref.linkable)
			color_links[value_key] = color_pref.linked_slot(prefs_datum.read_preference_raw(color_pref.type)) || ""
	data["color_links"] = color_links
	var/values_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - values_started)

	var/list/editor_data = list()
	var/list/editor_versions /*: list(text = null|num|text) */ = list()
	var/list/editor_static_patch = list()
	LAZYINITLIST(prefs_datum.window_editor_versions)
	if(!islist(prefs_datum.window_editor_versions[window_id]))
		prefs_datum.window_editor_versions[window_id] = list()
	var/list/window_editor_versions = prefs_datum.window_editor_versions[window_id]
	if(!islist(prefs_datum.window_editor_data_versions))
		prefs_datum.set_window_editor_data_versions(list())
	if(!islist(prefs_datum.window_editor_data_versions[window_id]))
		prefs_datum.set_window_editor_data_versions_at(window_id, list())
	var/list/window_data_versions = prefs_datum.window_editor_data_versions[window_id]
	// Catalogs this window asked for that were still building: sent with the first answer after they are built (the build pushes one).
	LAZYINITLIST(prefs_datum.catalogs_wanted_by_window)
	if(!islist(prefs_datum.catalogs_wanted_by_window[window_id]))
		prefs_datum.catalogs_wanted_by_window[window_id] = list()
	var/list/catalogs_wanted /*: list(json|text) */ = prefs_datum.catalogs_wanted_by_window[window_id]
	// Every shown editor has a key in both payloads (null = not sent this time: the window keeps what it has), so the wire shape has no optional field.
	for(var/datum/preference_editor/editor as anything in GLOB.preference_editors)
		if(editor.hidden)
			continue
		editor_data[editor.key] = null
		editor_static_patch[editor.key] = null
	var/static_patch_sent = FALSE
	var/list/editor_timings /*: list(text) */ = list() // editor key -> "data ms/catalog ms", logged when the answer was slow
	var/list/catalogs_sent /*: list(text) */ = list()
	var/list/catalogs_building /*: list(text) */ = list()
	for(var/datum/preference_editor/editor as anything in GLOB.preference_editors)
		if(!(editor.category in categories_to_send) || !character_editor_shown(editor, play_mode))
			continue
		// Data: built when something it may read changed since this window last got it (an editor reading state outside the settings, the
		// vore editors, builds it every time its tab is carried).
		var/data_ms = 0
		if(editor.data_reads_outside_prefs || !islist(window_data_versions[editor.key]))
			var/editor_started = TICK_USAGE_REAL
			var/list/previous_reads /*: list(path = num) */ = prefs_datum.editor_read_keys
			prefs_datum.set_editor_read_keys(list())
			try
				editor_data[editor.key] = editor.build_ui_data(prefs_datum)
			catch(var/exception/error)
				prefs_datum.set_editor_read_keys(previous_reads)
				throw error
			window_data_versions[editor.key] = prefs_datum.editor_read_keys
			prefs_datum.set_editor_read_keys(previous_reads)
			data_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - editor_started)
		// Catalog: never built here. One that is built ships; one that is not is started in a job, and the window gets it with the push
		// that job's end sends (until then the editor shows its loading state).
		var/editor_version = editor_version(editor.key)
		// Wanted: the window asked (a tab switch, the prefetch), was promised it while it built, or holds an older version of it.
		var/wants_catalog = force_catalogs || (editor.key in catalogs_wanted) || !isnull(window_editor_versions[editor.key])
		if(window_editor_versions[editor.key] == editor_version || !wants_catalog)
			editor_versions[editor.key] = editor_version
			editor_timings += "[editor.key] [round(data_ms, 0.1)]"
			continue
		var/list/payload = prefs_datum.editor_catalog_if_built(editor)
		if(isnull(payload))
			catalogs_wanted |= editor.key
			catalogs_building += editor.key
			editor_timings += "[editor.key] [round(data_ms, 0.1)] (catalog building)"
			continue
		catalogs_wanted -= editor.key
		editor_versions[editor.key] = editor_version
		editor_static_patch[editor.key] = payload
		editor_timings += "[editor.key] [round(data_ms, 0.1)]+catalog"
		catalogs_sent += editor.key
		static_patch_sent = TRUE
		window_editor_versions[editor.key] = editor_version
	data["editor_data"] = editor_data
	data["editor_versions"] = editor_versions
	if(static_patch_sent)
		data["editor_static_patch"] = editor_static_patch
	var/build_ms = TICK_DELTA_TO_MS(TICK_USAGE_REAL - catalog_started)
	data["catalog_build_ms"] = build_ms
	if(build_ms >= 40) // an update this slow is logged with where the time went
		log_world("PREFS_UI_SLOW: [prefs_datum.client()?.ckey] active [prefs_datum.open_category]: ui_data took [round(build_ms, 0.1)] ms for [length(categories_to_send)] tab(s) ([english_list(categories_to_send)]), catalogs sent for [length(catalogs_sent) ? english_list(catalogs_sent) : "none"], building [length(catalogs_building) ? english_list(catalogs_building) : "none"], force [force_catalogs]; index and pages [round(structure_ms, 0.1)] ms, values [round(values_ms, 0.1)] ms; editors data ms: [length(editor_timings) ? jointext(editor_timings, ", ") : "none"]")

	return data

/proc/cmp_category_entries(list/a /*: list(text = json) */, list/b /*: list(text = json) */) as num
	var/aidx = GLOB.category_order.Find(a["category"])
	var/bidx = GLOB.category_order.Find(b["category"])
	if(aidx && bidx)
		return aidx - bidx
	if(aidx)
		return -1
	if(bidx)
		return 1
	return cmptext(a["category"], b["category"])

/proc/cmp_group_by_sort_priority(list/a /*: record(sort_priority = num, * = json) */, list/b /*: record(sort_priority = num, * = json) */) as num
	return a["sort_priority"] - b["sort_priority"]

// Rebuild a single editor catalog on demand when the active browser slot has
// not received its current version.
/datum/preferences/proc/rebuild_editor_static_entry(datum/preference_editor/editor) as null
	if(!editor)
		return
	if(!islist(editor_static_cache))
		editor_static_cache = list()
	if(!catalog_step_running)
		creator_catalogs_built_inline++
		log_world("PREFS_CATALOG: [editor.key] built inline (outside the catalog job) for [client_ckey]")
	// An empty catalog is kept too: it is built (editor_catalog_if_built() reads presence, not size).
	editor_static_cache[editor.key] = editor.build_ui_static_data(src) || list()

/// The catalog of `editor` for this player when it is built (the shared one at this player's key, or this player's own), else null after
/// starting its build in a job: an answer never builds a catalog.
/datum/preferences/proc/editor_catalog_if_built(datum/preference_editor/editor) as /list /*returns: list(text = json)*/
	var/shared_key = editor.static_cache_key(src)
	if(!isnull(shared_key))
		var/list/by_key = GLOB.editor_static_shared[editor.key]
		if(islist(by_key) && (shared_key in by_key))
			return by_key[shared_key]
	else if(islist(editor_static_cache) && (editor.key in editor_static_cache))
		return editor_static_cache[editor.key]
	start_catalog_build(editor)
	return null

/// Queues the build of `editor`'s catalog in this player's catalog job (one job per player, one catalog per step), started if idle.
/datum/preferences/proc/start_catalog_build(datum/preference_editor/editor) as null
	queue_creator_build(editor.key)

/// Queues the pages of the tabs this player's window lists that are not built yet ("page:<tab>" in the same job as the catalogs).
/datum/preferences/proc/start_page_builds() as null
	for(var/category_key in category_index)
		if(!(category_key in category_static_cache))
			queue_creator_build("page:[category_key]")

/// Builds one tab's page in the job (skipped when an answer built it first), timed and logged.
/datum/preferences/proc/build_page_in_job(category_key as text) as null
	if(!(category_key in category_index) || (category_key in category_static_cache))
		return
	var/started = TICK_USAGE_REAL
	catalog_step_running = TRUE
	try
		build_tab_page(category_key)
	catch(var/exception/e)
		report_caught_exception(e, "page build of [category_key] for [client_ckey]")
	catalog_step_running = FALSE
	creator_pages_built_in_job++
	log_world("PREFS_PAGE: built [client_ckey]'s [category_key] page in the job in [round(TICK_DELTA_TO_MS(TICK_USAGE_REAL - started), 0.1)] ms ([length(catalog_build_queue)] left)")

/// Adds `key` (an editor key, or "page:<tab>") to this player's build job, started if idle.
/datum/preferences/proc/queue_creator_build(key as text) as null
	LAZYINITLIST(catalog_build_queue)
	if(key in catalog_build_queue)
		return
	LAZYADD(catalog_build_queue, key)
	if(catalog_build_running)
		return
	catalog_build_running = TRUE
	log_world("PREFS_CATALOG: [client_ckey] catalog job started for [english_list(catalog_build_queue)]")
	job(src, PROC_REF(catalog_build_step), budget = 20, then = PROC_REF(catalog_builds_done))

/// One catalog per step, timed and logged.
/datum/preferences/proc/catalog_build_step(datum/act/timer/A) as num
	if(!length(catalog_build_queue))
		return JOB_DONE
	var/editor_key = catalog_build_queue[1]
	catalog_build_queue.Cut(1, 2)
	if(editor_key == "preview:prepare")
		if(length(open_tguis) && client() && !mannequin_body)
			try
				render_preview(prepare_only = TRUE)
			catch(var/exception/e)
				report_caught_exception(e, "cold preview mannequin for [client_ckey]")
		// The queued render remains the fallback if preparation failed.
		return length(catalog_build_queue) ? JOB_MORE : JOB_DONE
	if(editor_key == "preview:render" || editor_key == "preview:push")
		if(editor_key == "preview:render")
			render_requested_preview()
		// A completed render and any new catalogs share the job's final push.
		return length(catalog_build_queue) ? JOB_MORE : JOB_DONE
	if(copytext(editor_key, 1, 6) == "page:")
		build_page_in_job(copytext(editor_key, 6))
		return length(catalog_build_queue) ? JOB_MORE : JOB_DONE
	var/datum/preference_editor/editor = GLOB.preference_editors_by_key[editor_key]
	if(editor)
		var/started = TICK_USAGE_REAL
		var/shared_key = editor.static_cache_key(src)
		catalog_step_running = TRUE
		try
			if(!isnull(shared_key))
				editor_static_shared_payload(editor, src)
			else
				rebuild_editor_static_entry(editor)
		catch(var/exception/e)
			report_caught_exception(e, "catalog build of [editor_key] for [client_ckey]")
			// Filed empty, so the answers stop asking for it (the editor shows no choices rather than the build looping).
			if(!isnull(shared_key))
				LAZYINITLIST(GLOB.editor_static_shared[editor.key])
				GLOB.editor_static_shared[editor.key][shared_key] = list()
			else
				LAZYINITLIST(editor_static_cache)
				editor_static_cache[editor.key] = list()
		catalog_step_running = FALSE
		creator_catalogs_built_in_job++
		log_world("PREFS_CATALOG: built [editor_key] for [client_ckey] in [round(TICK_DELTA_TO_MS(TICK_USAGE_REAL - started), 0.1)] ms ([isnull(shared_key) ? "this player's" : "shared, key [shared_key]"]; [length(catalog_build_queue)] left)")
	return length(catalog_build_queue) ? JOB_MORE : JOB_DONE

/// The queued catalogs are built: the open windows get them (each answer sends what its window was promised).
/datum/preferences/proc/catalog_builds_done(datum/act/timer/A) as null
	catalog_build_running = FALSE
	if(length(open_tguis) || data_push_pending)
		cancel_after(src, "preferences_data_push")
		cancel_after(src, "preferences_static_push")
		preview_pending = FALSE
		flush_data_push()
	else
		schedule_static_push()

/datum/preference_middleware/character_setup/get_ui_static_data(mob/user)
	var/list/data = ..()
	data["text_markers"] = GLOB.speech_toppings // the chat's emphasis markers: the text boxes format as the say preview does
	return data

CAPABILITIES(/datum/preference_middleware/character_setup)
	op("select_category", ui_act("select_category", arg("category", schema_text(4096)), arg("force_catalogs", bool())), then(PROC_REF(ui_act_select_category)))
	op("prefetch_categories", ui_act("prefetch_categories", arg("category", schema_text(4096))), then(PROC_REF(ui_act_prefetch_categories)))
	op("update_preference", ui_act("update_preference", arg("key", schema_text(4096)), arg("value"), arg("edit", num(), optional = TRUE), arg("owner", schema_text(128), optional = TRUE)), then(PROC_REF(ui_act_update_preference)))
	op("pick_color", ui_act("pick_color", arg("key", schema_text(4096))), asks(/datum/prompt/color/prefs/entry, fields = list("title" = "Color", "question" = "Pick a color", "default" = computed(PROC_REF(pick_color_default)), "preferences" = computed(PROC_REF(prefs_of_setup)), "pref_key" = computed(PROC_REF(pick_color_key))), step = "color", when_proc = PROC_REF(pick_color_writable)), then(PROC_REF(ui_act_pick_color)))
	op("inspect_flavor", ui_act("inspect_flavor"), then(PROC_REF(ui_act_inspect_flavor)))
	op("inspect_ooc_notes", ui_act("inspect_ooc_notes"), then(PROC_REF(ui_act_inspect_ooc_notes)))
	op("editor_action", ui_act("editor_action", arg("action", schema_text(128)), arg("editor", schema_text(128)), arg("params"), arg("owner", schema_text(128), optional = TRUE)), then(PROC_REF(ui_act_editor_action)))
/datum/preference_middleware/character_setup/proc/ui_act_select_category(datum/act/op/A, category as text, force_catalogs as num) as num
	var/mob/user = A.actor
	var/datum/tgui/ui = A.window_ui() || SStgui.get_open_ui(user, src) // the window the button was pressed in
	ensure_category_cache()
	var/category_key = category
	var/window_id = ui?.window()?.id || "unpooled"
	if(!(category_key in preferences().category_index))
		// Answered (TRUE sends the update) with the tab marked gone, so the window drops it instead of asking again every 2 s.
		note_category_gone(category_key, window_id, "select")
		return TRUE
	var/was_loadout = preferences().open_category == "loadout"
	preferences().open_category = category_key
	if(was_loadout != (category_key == "loadout")) // the loadout tab always dresses the preview
		preferences().update_preview_icon_lazy()
	note_category_selected(category_key, window_id, force_catalogs)
	return TRUE

/// A window asked for a tab that has no page for this player: its next answer names it in gone_categories (logged there).
/datum/preference_middleware/character_setup/proc/note_category_gone(category_key as text, window_id as text, why as text) as null
	var/datum/preferences/prefs_datum = preferences()
	LAZYINITLIST(prefs_datum.gone_by_window)
	var/list/gone /*: list(json|text) */ = prefs_datum.gone_by_window[window_id]
	if(!islist(gone))
		gone = list()
		prefs_datum.gone_by_window[window_id] = gone
	gone |= category_key
	log_world("PREFS_UI: [prefs_datum.client()?.ckey]'s window [window_id] asked ([why]) for tab [category_key], which has no page; index [english_list(prefs_datum.category_index)]")

/// A window switched to a category. Its answer carries the category's catalogs the window lacks, so a switch is one
/// round-trip (it used to answer without them and React asked again). force_catalogs: the client has lost what it was
/// sent, so forget the versions it holds.
/datum/preference_middleware/character_setup/proc/note_category_selected(category_key as text, window_id as text, force_catalogs as num) as null
	var/datum/preferences/prefs_datum = preferences()
	LAZYINITLIST(prefs_datum.force_catalogs_by_window)
	prefs_datum.force_catalogs_by_window[window_id] = TRUE
	// A switched-to tab gets its editors' data fresh (what they read outside the settings may have moved since the window last had it).
	var/list/received = prefs_datum.window_editor_data_versions?[window_id]
	if(islist(received))
		var/list/retained = received.Copy()
		for(var/datum/preference_editor/editor as anything in GLOB.preference_editors)
			if(editor.category == category_key)
				retained -= editor.key
		prefs_datum.set_window_editor_data_versions_at(window_id, retained)
	if(!force_catalogs)
		return
	if(islist(prefs_datum.window_category_versions?[window_id]))
		prefs_datum.window_category_versions[window_id] -= category_key
	if(islist(prefs_datum.window_editor_versions?[window_id]))
		for(var/datum/preference_editor/editor as anything in GLOB.preference_editors)
			if(!editor.hidden && editor.category == category_key)
				prefs_datum.window_editor_versions[window_id] -= editor.key

/// Sent by a window, one tab at a time, once its page renders: the next update also carries that tab (see get_ui_data).
/datum/preference_middleware/character_setup/proc/ui_act_prefetch_categories(datum/act/op/A, category as text) as num
	var/datum/tgui/ui = A.window_ui() || SStgui.get_open_ui(A.actor, src)
	var/datum/preferences/prefs_datum = preferences()
	LAZYINITLIST(prefs_datum.prefetch_by_window)
	var/window_id = ui?.window()?.id || "unpooled"
	ensure_category_cache()
	if(!(category in prefs_datum.category_index))
		note_category_gone(category, window_id, "prefetch")
		return TRUE
	var/list/wanted /*: list(json|text) */ = prefs_datum.prefetch_by_window[window_id]
	if(!islist(wanted))
		wanted = list()
		prefs_datum.prefetch_by_window[window_id] = wanted
	wanted |= category
	return TRUE

// Single-pref update from the auto-renderer.

/datum/preference_middleware/character_setup/proc/ui_act_update_preference(datum/act/op/A, key_arg as text, value_arg, edit as num, owner as text) as num
	var/mob/user = A.actor
	var/key = key_arg
	var/datum/preference/pref = GLOB.preference_entries_by_key[key]
	var/datum/preferences/prefs = preferences()
	var/accepted = FALSE
	// A queued edit must not follow a slot change. The token identifies the
	// displayed character, never permission to modify it.
	if(!isnull(owner) && owner != "[REF(prefs)]-[prefs.default_slot]")
		log_tgui_lifecycle(user, "Ignored character edit for a superseded slot.")
	else if(pref)
		if(!pref.is_client_writable(prefs))
			log_world("update_preference: [user?.ckey] attempted to write non-client-writable pref [key]")
		else
			accepted = !!prefs.update_preference(pref, value_arg)
	// Generation-aware windows settle through the command receipt. Only a
	// legacy document without a command id requests a separate edit answer.
	if(edit && owner)
		var/datum/tgui/ui = A.window_ui()
		var/datum/tgui_window/shell = ui?.window()
		if(shell && shell.locked_by() == ui && ui.user == user)
			shell.send_message("preference/result", list("generation" = shell.generation, "owner" = owner, "edit" = edit, "key" = key, "accepted" = accepted))
	return accepted ? OP_OK : OP_REFUSED

// Color picker for /datum/preference/color subtypes' widgets. The React side has no
// reliable native color input, so it asks BYOND to open tgui_color_picker; the
// chosen value is written through the same update_preference path so constraints
// and apply-hooks fire identically to a typed write.

/datum/preference_middleware/character_setup/proc/ui_act_pick_color(datum/act/op/A, key as text) as num
	var/datum/preference/pref = GLOB.preference_entries_by_key[key]
	if(!pref || !pref.is_client_writable(preferences()))
		return FALSE
	var/picked = A.step_value("color")
	if(isnull(picked))
		return FALSE
	return preferences().update_preference(pref, picked)

/// The picker opens for a known preference (the handler refuses one the client may not write).
/datum/preference_middleware/character_setup/proc/pick_color_writable(datum/act/op/A) as num
	return !isnull(GLOB.preference_entries_by_key[A.args["key"]])

/datum/preference_middleware/character_setup/proc/pick_color_key(datum/act/op/A) as text
	return A.args["key"]

/datum/preference_middleware/character_setup/proc/prefs_of_setup(datum/act/op/A) as /datum/preferences
	return preferences()

/datum/preference_middleware/character_setup/proc/pick_color_default(datum/act/op/A) /*returns: json|path*/
	var/datum/preference/pref = GLOB.preference_entries_by_key[A.args["key"]]
	return (pref && preferences().read_preference(pref.type)) || "#000000"

// Atomic multi-pref operation handled by a registered editor.

/datum/preference_middleware/character_setup/proc/ui_act_editor_action(datum/act/op/A, action_arg as text, editor_arg as text, params_arg, owner as text) as num
	var/mob/user = A.actor
	var/datum/preferences/prefs = preferences()
	if(!isnull(owner) && owner != "[REF(prefs)]-[prefs.default_slot]")
		log_tgui_lifecycle(user, "Ignored editor action for a superseded character slot.")
		return FALSE
	if(!isnull(params_arg) && !islist(params_arg))
		return FALSE
	var/editor_key = editor_arg
	var/datum/preference_editor/editor = GLOB.preference_editors_by_key[editor_key]
	if(!editor)
		return FALSE
	var/result = editor.handle_action(preferences(), action_arg, params_arg, user, A.window_ui())
	// An editor action may change state its data reads beyond the settings (the vore editors write the body's vore state).
	preferences().note_editor_data_changed(null, editor.key)
	// Switching human/robot/pAI mode changes which category groups exist.
	// Drop the structure cache and bump its version; each pooled browser
	// receives the new active-category patch on its next update.
	if(result == PREF_UPDATE_ACCEPTED && editor_key == "species_picker")
		preferences().invalidate_category_cache()
	return (result == PREF_UPDATE_ACCEPTED)

/// A colour for one /datum/preference/color entry. Re-checked: the entry is still accessible.
/datum/prompt/color/prefs/entry
	var/pref_key //: text|null

/datum/prompt/color/prefs/entry/recheck_extra()
	. = ..()
	if(.)
		return
	var/datum/preference/pref = GLOB.preference_entries_by_key[pref_key]
	if(!pref || !pref.is_accessible(preferences))
		return "not accessible"

/// The preview mannequin as this character is now: the settings applied and dressed as the preview shows it.
/datum/preferences/proc/inspection_mannequin() as /mob/living/carbon/human/dummy/mannequin
	var/mob/living/carbon/human/dummy/mannequin/mannequin = get_mannequin(client_ckey)
	mannequin.delete_inventory(TRUE)
	dress_preview_mob(mannequin, open_category == "loadout")
	// OOC notes and their style reach a human only when its client logs in (update_icons.dm); the mannequin has none, so apply them here
	// through the prefs' own apply_to_living.
	for(var/datum/preference/preference as anything in get_preferences_in_priority_order())
		if(preference.savefile_identifier == PREFERENCE_CHARACTER && (istype(preference, /datum/preference/text/living) || istype(preference, /datum/preference/toggle/living)))
			preference.apply_to_living(mannequin, read_preference(preference.type))
	return mannequin

/// What examining this character prints below its gear: flavor text, custom link and the OOC notes links, from the examine's own proc.
/datum/preferences/proc/examine_profile_text() as text
	var/mob/living/carbon/human/mannequin = inspection_mannequin()
	return examine_block(span_infoplain("[jointext(mannequin.examine_profile_lines(), "<br>")]"))

/// The flavor text in the player's chat, as an examining player sees it.
/datum/preference_middleware/character_setup/proc/ui_act_inspect_flavor(datum/act/op/A) as num
	to_chat(A.actor, preferences().examine_profile_text())
	return FALSE

/// The OOC notes window other players open from examine, for this character.
/datum/preference_middleware/character_setup/proc/ui_act_inspect_ooc_notes(datum/act/op/A) as num
	preferences().open_ooc_inspection(A.actor)
	return FALSE

/// The OOC notes window others open from examine, on this character's preview mannequin, held open for `user` wherever they are (a lobby player
/// is never near the mannequin, and the default state closed it at once). Returns the panel.
/datum/preferences/proc/open_ooc_inspection(mob/user) as /datum
	var/mob/living/carbon/human/mannequin = inspection_mannequin()
	mannequin.ooc_notes_window(user, GLOB.tgui_always_state, TRUE)
	return handle_get(ALAZYACCESS(GLOB.ooc_notes_panels, handle_of(mannequin)))
