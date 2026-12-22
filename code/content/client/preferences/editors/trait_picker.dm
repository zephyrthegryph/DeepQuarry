// Trait picker composite editor.
// Owns the workflow for selecting positive/neutral/negative traits with point budget +
// max-traits enforcement + species/synth/meatbag filtering.
//
// Wire actions (sent via editor_action):
//   "add_trait"   { category: "pos"|"neu"|"neg", trait_path: "/datum/trait/..." }
//   "replace_trait" { category, previous, trait_path } changes a variant with a single write.
//   "remove_trait" { category: "pos"|"neu"|"neg", trait_path: "..." }
//   "toggle_cheating"
//   "set_blood_color" { color: "#XXXXXX" }

/datum/preference_editor/trait_picker
	key = "trait_picker"
	category = "traits"
	sort_order = 10
	display_name = "Traits"
	pref_keys = list("pos_traits", "neu_traits", "neg_traits", "blood_color", "traits_cheating", "starting_trait_points", "max_traits")

/// The wire shape of /datum/preference_editor/trait_picker's build_ui_data() (an empty assoc list encodes as [] in JSON).
UI_SCHEMA(pref_editor_trait_picker, row(blood_color = schema_text(), traits_cheating = num(), starting_trait_points = num(), max_traits = num(), points_used = num(), total_traits = num(), pos_traits = list_of(schema_text()), neu_traits = list_of(schema_text()), neg_traits = list_of(schema_text())))
/// ...and of its build_ui_static_data().
UI_SCHEMA(pref_editor_trait_picker_static, row(all_traits = map_of(schema_text(), row(name = schema_text(), desc = schema_text(), cost = num(), category = num())), positive_traits = list_of(schema_text()), neutral_traits = list_of(schema_text()), negative_traits = list_of(schema_text())))

/datum/preference_editor/trait_picker/build_ui_data(datum/preferences/preferences)
	var/list/pos_traits = preferences.read_preference(/datum/preference/typed_list/traits/pos_traits) || list()
	var/list/neu_traits = preferences.read_preference(/datum/preference/typed_list/traits/neu_traits) || list()
	var/list/neg_traits = preferences.read_preference(/datum/preference/typed_list/traits/neg_traits) || list()

	var/points_used = 0
	for(var/T in (pos_traits + neu_traits + neg_traits))
		points_used += GLOB.traits_costs[T] || 0

	var/total_traits = pos_traits.len + neg_traits.len

	return list(
		"blood_color" = preferences.read_preference(/datum/preference/color/human/blood_color),
		"traits_cheating" = preferences.read_preference(/datum/preference/numeric/human/traits_cheating),
		"starting_trait_points" = preferences.trait_point_budget(),
		"max_traits" = preferences.read_preference(/datum/preference/numeric/human/max_traits),
		"points_used" = points_used,
		"total_traits" = total_traits,
		"pos_traits" = simplify_trait_list(pos_traits),
		"neu_traits" = simplify_trait_list(neu_traits),
		"neg_traits" = simplify_trait_list(neg_traits),
	)

/// Match the three preference inputs of is_trait_takeable_by. The same key
/// versions the browser's catalog after a slot load or species change.
/datum/preference_editor/trait_picker/static_cache_key(datum/preferences/preferences)
	if(!preferences)
		return ""
	var/species = preferences.read_preference(/datum/preference/choiced/species)
	var/synth = preferences.read_preference(/datum/preference/toggle/human/dirty_synth)
	var/organic = preferences.read_preference(/datum/preference/toggle/human/gross_meatbag)
	return "[species]|[synth]|[organic]"

/datum/preference_editor/trait_picker/build_ui_static_data(datum/preferences/preferences)
	var/list/all_traits /*: list(text = list(text = num|text)) */ = list()
	for(var/path in GLOB.all_traits)
		var/datum/trait/T = GLOB.all_traits[path]
		if(T.hidden || !is_trait_takeable_by(path, preferences))
			continue
		all_traits["[path]"] = list(
			"name" = T.name,
			"desc" = T.desc,
			"cost" = T.cost,
			"category" = T.category,
		)
	return list(
		"all_traits" = all_traits,
		"positive_traits" = paths_to_text(GLOB.positive_traits, all_traits),
		"neutral_traits" = paths_to_text(GLOB.neutral_traits, all_traits),
		"negative_traits" = paths_to_text(GLOB.negative_traits, all_traits),
	)

/datum/preference_editor/trait_picker/proc/ui_act_add_trait(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	var/trait_path = params["trait_path"]
	if(!trait_path)
		return PREF_UPDATE_REJECTED
	var/list_type = pref_for_category(params["category"])
	if(!list_type)
		return PREF_UPDATE_REJECTED
	preferences.update_many(src, PROC_REF(add_trait_atomic), list(preferences, list_type, trait_path))
	return PREF_UPDATE_ACCEPTED

/datum/preference_editor/trait_picker/proc/ui_act_remove_trait(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	var/trait_path = params["trait_path"]
	var/list_type = pref_for_category(params["category"])
	if(!trait_path || !list_type)
		return PREF_UPDATE_REJECTED
	var/list/current = preferences.read_preference(list_type)
	current -= trait_path
	preferences.update_preference_by_type(list_type, current)
	return PREF_UPDATE_ACCEPTED

/datum/preference_editor/trait_picker/proc/ui_act_toggle_cheating(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	var/cur = preferences.read_preference(/datum/preference/numeric/human/traits_cheating)
	preferences.update_preference_by_type(/datum/preference/numeric/human/traits_cheating, !cur)
	return PREF_UPDATE_ACCEPTED

/datum/preference_editor/trait_picker/proc/ui_act_set_blood_color(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	// open BYOND's color picker so the user can actually pick a color.
	var/current = preferences.read_preference(/datum/preference/color/human/blood_color) || "#A10808"
	open_request(src, /datum/prompt/color/prefs, PROC_REF(blood_color_picked), answerer = user, title = "Color picker", question = "Blood color", default = current, preferences = preferences)
	return PREF_UPDATE_UNCHANGED

/datum/preference_editor/trait_picker/proc/blood_color_picked(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/color/prefs/ask = A.answer
	ask.preferences.update_preference_by_type(/datum/preference/color/human/blood_color, sanitize_hexcolor(ask.value, default="#A10808"))
	SStgui.update_uis(ask.preferences)

/datum/preference_editor/trait_picker/proc/add_trait_atomic(datum/preferences/preferences, list_type /*: path */, trait_path /*: path */) as null
	var/list/current = preferences.read_preference(list_type)
	if(trait_path in current)
		return
	current += trait_path
	preferences.update_preference_by_type(list_type, current)

/datum/preference_editor/trait_picker/proc/pref_for_category(category_key /*: text */) /*returns: path*/
	switch(category_key)
		if("pos")
			return /datum/preference/typed_list/traits/pos_traits
		if("neu")
			return /datum/preference/typed_list/traits/neu_traits
		if("neg")
			return /datum/preference/typed_list/traits/neg_traits

/datum/preference_editor/trait_picker/proc/simplify_trait_list(list/traits /*: list(path) */) as /list /*returns: list(text)*/
	var/list/out /*: list(text) */ = list()
	for(var/path in traits)
		out += "[path]"
	return out

/datum/preference_editor/trait_picker/proc/paths_to_text(list/path_list /*: list(path /datum/trait = /datum/trait) */, list/catalog /*: list(text = json) */) as /list /*returns: list(text)*/
	var/list/out /*: list(text) */ = list()
	for(var/path in path_list)
		if(catalog["[path]"])
			out += "[path]"
	return out

/// /datum/preference_editor/trait_picker's actions (the character setup window's "editor_action" messages): each one's arguments go through their schemas first.
/datum/preference_editor/trait_picker/handle_action(datum/preferences/preferences, action as text, list/params /*: list(text = json) */, mob/user)
	var/list/typed
	switch(action)
		if("replace_trait")
			typed = payload_args(src, params, list("category" = null, "previous" = schema_path(/datum/trait), "trait_path" = schema_path(/datum/trait)))
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			// A failed or stale swap must preserve the previous selection.
			var/list_type = pref_for_category(typed["category"])
			var/previous = typed["previous"]
			var/replacement = typed["trait_path"]
			var/datum/trait/trait = GLOB.all_traits[replacement]
			if(!list_type || !trait || trait.hidden)
				return PREF_UPDATE_REJECTED
			var/datum/preference/typed_list/traits/bucket = GLOB.preference_entries[list_type]
			if(!bucket.entry_is_pickable(replacement, preferences))
				return PREF_UPDATE_REJECTED
			var/list/current = preferences.read_preference(list_type)
			var/index = current.Find(previous)
			if(!index || (replacement in current))
				return PREF_UPDATE_REJECTED
			current[index] = replacement
			return preferences.update_preference_by_type(list_type, current) ? PREF_UPDATE_ACCEPTED : PREF_UPDATE_REJECTED
		if("add_trait")
			typed = payload_args(src, params, list("category" = null, "trait_path" = schema_path(/datum)))
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_add_trait(user, typed, preferences, null, action)
		if("remove_trait")
			typed = payload_args(src, params, list("category" = null, "trait_path" = schema_path(/datum)))
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_remove_trait(user, typed, preferences, null, action)
		if("toggle_cheating")
			typed = payload_args(src, params, list())
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_toggle_cheating(user, typed, preferences, null, action)
		if("set_blood_color")
			typed = payload_args(src, params, list())
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_set_blood_color(user, typed, preferences, null, action)
	return ..()
