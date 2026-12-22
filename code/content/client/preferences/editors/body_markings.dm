// Body markings composite editor.
//
// Wire actions:
//   "add"           { marking: "MarkingName" }
//   "remove"        { marking: "MarkingName" }
//   "move_up"       { marking: "..." }
//   "move_down"     { marking: "..." }
//   "set_color"     { marking, color }
//   "set_zone_color" { marking, zone, color }
//   "toggle_zone"   { marking, zone, on }
//   "toggle_all"    { marking, on }
//   "set_color_value" { marking, color, zone? }  (no picker: the colour is given, a hex or a palette slot name)

/datum/preference_editor/body_markings
	key = "body_markings"
	category = "appearance"
	group = "markings"
	sort_order = 100
	display_name = "Body Markings"
	pref_keys = list("body_markings")

/// The wire shape of /datum/preference_editor/body_markings's build_ui_data() (an empty assoc list encodes as [] in JSON).
UI_SCHEMA(pref_editor_body_markings, row(markings = map_of(schema_text(), map_of(schema_text(), one_of(row(color = schema_text(), on = num()), schema_text()))), links = map_of(schema_text(), map_of(schema_text(), schema_text())), species = nullable(schema_text()), incompatible = list_of(schema_text()), body = list_of(row(icon = schema_text(), icon_state = schema_text(), color = nullable(schema_text()), blend = schema_text())), hair = nullable(row(icon = schema_text(), icon_state = schema_text(), color = schema_text(), blend = schema_text()))))
/// ...and of its build_ui_static_data().
UI_SCHEMA(pref_editor_body_markings_static, row(available_styles = map_of(schema_text(), row(name = schema_text(), category = schema_text(), body_parts = list_of(schema_text()), icon = schema_text(), icon_state = schema_text())), categories = list_of(schema_text())))

/datum/preference_editor/body_markings/build_ui_data(datum/preferences/preferences)
	var/list/markings = preferences.read_preference(/datum/preference/body_markings) || list()
	var/list/payload = list()
	for(var/M in markings)
		payload[M] = markings[M]
	var/datum/species/S = GLOB.all_species[preferences.read_preference(/datum/preference/choiced/species)]
	// Which zones link to a slot: the window highlights the slot, the payload above carries the resolved colours.
	var/list/links = list()
	var/list/stored = preferences.read_preference_raw(/datum/preference/body_markings)
	for(var/M in stored)
		var/list/zones = stored[M]
		if(!islist(zones))
			continue
		var/list/marking_links = list()
		for(var/zone in zones)
			var/list/entry = zones[zone]
			var/link = islist(entry) ? entry["color"] : entry
			if(color_slot_type(link))
				marking_links[zone] = link
		if(length(marking_links))
			links[M] = marking_links
	return list(
		"markings" = payload,
		"links" = links,
		"species" = S?.name,
		"incompatible" = incompatible_markings(preferences),
		// The try-on preview beside the marking list draws the character's own body and hair.
		"body" = own_body_layers(preferences),
		"hair" = own_hair_layer(preferences),
	)

/// Names of the markings the character's species (or custom base) cannot wear, the ones
/// get_available_styles() leaves out. Memoised per species/base pair (it walks ~700 markings).
/datum/preference_editor/body_markings/proc/incompatible_markings(datum/preferences/preferences) as /list /*returns: list(text)*/
	var/static/list/by_species /*: list(text = list(text)) */ = list()
	var/cache_key = "[preferences.read_preference(/datum/preference/choiced/species)]|[preferences.read_preference(/datum/preference/text/human/custom_base)]"
	if(!islist(by_species[cache_key]))
		var/list/allowed /*: list(text = /datum/sprite_accessory|null) */ = preferences.get_available_styles(GLOB.body_marking_styles_list)
		var/list/out /*: list(text) */ = list()
		for(var/name in GLOB.body_marking_styles_list)
			if(!(name in allowed))
				out += name
		by_species[cache_key] = out
	var/list/cached /*: list(text) */ = by_species[cache_key]
	return cached.Copy()

/datum/preference_editor/body_markings/proc/ui_act_set_color_value(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	var/list/markings = deep_copy_list_alt(preferences.read_preference_raw(/datum/preference/body_markings))
	var/M = params["marking"]
	var/color = params["color"]
	if(!islist(markings) || !(M in markings) || !istext(color))
		return PREF_UPDATE_REJECTED
	if(!color_slot_type(color))
		if(!findtext(color, GLOB.is_color))
			return PREF_UPDATE_REJECTED
		color = sanitize_hexcolor(color)
	var/zone = params["zone"]
	if(zone)
		if(!islist(markings[M]) || !islist(markings[M][zone]))
			return PREF_UPDATE_REJECTED
		markings[M][zone]["color"] = color
	else
		markings[M] = preferences.mass_edit_marking_list(M, FALSE, TRUE, markings[M], color = color)
	preferences.update_preference_by_type(/datum/preference/body_markings, markings)
	return PREF_UPDATE_ACCEPTED

/datum/preference_editor/body_markings/build_ui_static_data(datum/preferences/preferences)
	var/list/styles /*: list(text = list(text = list(text)|null|text)) */ = list()
	for(var/path in GLOB.body_marking_styles_list)
		var/datum/sprite_accessory/marking/S = GLOB.body_marking_styles_list[path]
		// expose icon ref + the per-zone state so the React side can render a
		// colorized preview via ColorizedImage. icon_state is the BP_TORSO variant by
		// default; the front-end can swap zones if it wants.
		var/icon_state = S.icon_state
		if(LAZYLEN(S.body_parts))
			icon_state += "-[S.body_parts[1]]"
		styles[path] = list(
			"name" = S.name,
			"category" = S.category,
			"body_parts" = S.body_parts || list(),
			"icon" = "[REF(S.icon)]",
			"icon_state" = icon_state,
		)
	// The picker lists the categories in this order and groups each marking under its own.
	return list("available_styles" = styles, "categories" = MARKING_CATEGORIES)

/datum/preference_editor/body_markings/proc/ui_act_add(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	var/list/markings = deep_copy_list_alt(preferences.read_preference_raw(/datum/preference/body_markings))
	if(!islist(markings))
		markings = list()
	var/M = params["marking"]
	if(!M || (M in markings) || !(M in GLOB.body_marking_styles_list))
		return PREF_UPDATE_REJECTED
	markings[M] = preferences.mass_edit_marking_list(M, color = "secondary") // a new marking starts on the palette
	preferences.update_preference_by_type(/datum/preference/body_markings, markings)
	return PREF_UPDATE_ACCEPTED

/datum/preference_editor/body_markings/proc/ui_act_remove(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	var/list/markings = deep_copy_list_alt(preferences.read_preference_raw(/datum/preference/body_markings))
	if(!islist(markings))
		markings = list()
	markings -= params["marking"]
	preferences.update_preference_by_type(/datum/preference/body_markings, markings)
	return PREF_UPDATE_ACCEPTED

/datum/preference_editor/body_markings/proc/ui_act_move_up(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	var/list/markings = deep_copy_list_alt(preferences.read_preference_raw(/datum/preference/body_markings))
	if(!islist(markings))
		markings = list()
	var/start = markings.Find(params["marking"])
	if(!start)
		return PREF_UPDATE_REJECTED
	if(start != 1)
		moveElement(markings, start, start - 1)
	else
		moveElement(markings, start, markings.len + 1)
	preferences.update_preference_by_type(/datum/preference/body_markings, markings)
	return PREF_UPDATE_ACCEPTED

/datum/preference_editor/body_markings/proc/ui_act_move_down(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	var/list/markings = deep_copy_list_alt(preferences.read_preference_raw(/datum/preference/body_markings))
	if(!islist(markings))
		markings = list()
	var/start = markings.Find(params["marking"])
	if(!start)
		return PREF_UPDATE_REJECTED
	if(start != markings.len)
		moveElement(markings, start, start + 2)
	else
		moveElement(markings, start, 1)
	preferences.update_preference_by_type(/datum/preference/body_markings, markings)
	return PREF_UPDATE_ACCEPTED

/datum/preference_editor/body_markings/proc/ui_act_set_color(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	var/list/markings = preferences.read_preference(/datum/preference/body_markings)
	if(!islist(markings))
		markings = list()
	// open BYOND's color picker dialog. The client sends just the marking
	// key; we prompt the user, sanitize, then apply across all zones of the marking.
	var/M = params["marking"]
	if(!(M in markings))
		return PREF_UPDATE_REJECTED
	var/seed = "#FFFFFF"
	if(islist(markings[M]) && length(markings[M]))
		for(var/zone in markings[M])
			if(markings[M][zone]["color"])
				seed = markings[M][zone]["color"]
				break
	// The pick lands in marking_color_picked(), which writes and refreshes the UI.
	open_request(src, /datum/prompt/color/prefs/marking, PROC_REF(marking_color_picked), answerer = user, title = "Color picker", question = "Marking color", default = seed, preferences = preferences, marking = M)
	return PREF_UPDATE_UNCHANGED

/datum/preference_editor/body_markings/proc/ui_act_set_zone_color(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	var/list/markings = preferences.read_preference(/datum/preference/body_markings)
	if(!islist(markings))
		markings = list()
	var/M = params["marking"]
	var/zone = params["zone"]
	if(!(M in markings) || !islist(markings[M]) || !(zone in markings[M]))
		return PREF_UPDATE_REJECTED
	var/seed = markings[M][zone]["color"] || "#FFFFFF"
	open_request(src, /datum/prompt/color/prefs/marking, PROC_REF(zone_color_picked), answerer = user, title = "Color picker", question = "Zone color: [zone]", default = seed, preferences = preferences, marking = M, zone = zone)
	return PREF_UPDATE_UNCHANGED

/datum/preference_editor/body_markings/proc/ui_act_toggle_zone(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	var/list/markings = deep_copy_list_alt(preferences.read_preference_raw(/datum/preference/body_markings))
	if(!islist(markings))
		markings = list()
	var/M = params["marking"]
	var/zone = params["zone"]
	if(!(M in markings) || !islist(markings[M]) || !(zone in markings[M]))
		return PREF_UPDATE_REJECTED
	markings[M][zone]["on"] = !markings[M][zone]["on"]
	preferences.update_preference_by_type(/datum/preference/body_markings, markings)
	return PREF_UPDATE_ACCEPTED

/datum/preference_editor/body_markings/proc/ui_act_toggle_all(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	var/list/markings = deep_copy_list_alt(preferences.read_preference_raw(/datum/preference/body_markings))
	if(!islist(markings))
		markings = list()
	var/M = params["marking"]
	var/on = params["on"]
	if(!(M in markings))
		return PREF_UPDATE_REJECTED
	markings[M] = preferences.mass_edit_marking_list(M, TRUE, FALSE, markings[M], on = on)
	preferences.update_preference_by_type(/datum/preference/body_markings, markings)
	return PREF_UPDATE_ACCEPTED

/// A colour for a preference, picked from the character setup UI. Re-checked on the answer:
/// the picker's prefs are still the ones being edited (a character swap mid-pick must not write
/// to the wrong /datum/preferences). The answer proc writes and refreshes the UI itself.
/datum/prompt/color/prefs
	timeout = 0
	var/datum/preferences/preferences

CAPABILITIES(/datum/prompt/color/prefs)
	ref_one(nameof(preferences), /datum/preferences)

/datum/prompt/color/prefs/prepare(datum/act/A)
	..()
	var/datum/preferences/captured_preferences = preferences
	rel_clear(src, nameof(preferences))
	rel_set(src, nameof(preferences), captured_preferences)

/datum/prompt/color/prefs/recheck_extra()
	return (!QDELETED(preferences) && answerer.client?.prefs && answerer.client.prefs == preferences) ? null : "prefs changed"

/// A body marking's colour (all zones, or one `zone`). Re-checked: the marking (and zone) still exists.
/datum/prompt/color/prefs/marking
	var/marking //: text|null
	var/zone //: text|null

/datum/prompt/color/prefs/marking/recheck_extra()
	. = ..()
	if(.)
		return
	var/list/markings = preferences.read_preference(/datum/preference/body_markings)
	if(!(marking in markings) || (zone && (!islist(markings[marking]) || !(zone in markings[marking]))))
		return "marking gone"

/datum/preference_editor/body_markings/proc/marking_color_picked(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/color/prefs/marking/ask = A.answer
	var/datum/preferences/preferences = ask.preferences
	var/list/markings = deep_copy_list_alt(preferences.read_preference_raw(/datum/preference/body_markings))
	var/M = ask.marking
	markings[M] = preferences.mass_edit_marking_list(M, FALSE, TRUE, markings[M], color = sanitize_hexcolor(ask.value))
	preferences.update_preference_by_type(/datum/preference/body_markings, markings)
	SStgui.update_uis(preferences)

/datum/preference_editor/body_markings/proc/zone_color_picked(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/color/prefs/marking/ask = A.answer
	var/datum/preferences/preferences = ask.preferences
	var/list/markings = deep_copy_list_alt(preferences.read_preference_raw(/datum/preference/body_markings))
	markings[ask.marking][ask.zone]["color"] = sanitize_hexcolor(ask.value)
	preferences.update_preference_by_type(/datum/preference/body_markings, markings)
	SStgui.update_uis(preferences)

/// /datum/preference_editor/body_markings's actions (the character setup window's "editor_action" messages): each one's arguments go through their schemas first.
/datum/preference_editor/body_markings/handle_action(datum/preferences/preferences, action as text, list/params /*: list(text = json) */, mob/user)
	var/list/typed
	switch(action)
		if("add")
			typed = payload_args(src, params, list("marking" = null))
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_add(user, typed, preferences, null, action)
		if("remove")
			typed = payload_args(src, params, list("marking" = null))
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_remove(user, typed, preferences, null, action)
		if("move_up")
			typed = payload_args(src, params, list("marking" = null))
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_move_up(user, typed, preferences, null, action)
		if("move_down")
			typed = payload_args(src, params, list("marking" = null))
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_move_down(user, typed, preferences, null, action)
		if("set_color")
			typed = payload_args(src, params, list("marking" = null))
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_set_color(user, typed, preferences, null, action)
		if("set_color_value")
			typed = payload_args(src, params, list("marking" = schema_text(4096), "color" = schema_text(16), "zone" = schema_text(64)))
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_set_color_value(user, typed, preferences, null, action)
		if("set_zone_color")
			typed = payload_args(src, params, list("marking" = null, "zone" = schema_text(4096)))
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_set_zone_color(user, typed, preferences, null, action)
		if("toggle_zone")
			typed = payload_args(src, params, list("marking" = schema_text(4096), "zone" = schema_text(4096)))
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_toggle_zone(user, typed, preferences, null, action)
		if("toggle_all")
			typed = payload_args(src, params, list("marking" = null, "on" = num()))
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_toggle_all(user, typed, preferences, null, action)
	return ..()
