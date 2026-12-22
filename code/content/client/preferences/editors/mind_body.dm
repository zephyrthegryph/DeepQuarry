// Mind/Body specialty editor.
//
// build_ui_data        — current spent-per-category + selected perk paths.
// build_ui_static_data — every category, every tree, every perk meta (name, icon,
//                        desc, cost, requires, category, tree). Read by React to
//                        render the tab strip + perk grid.
// handle_action        — add_perk / remove_perk (no more set_body_points — linear
//                        conditioning was retired in P7).

/datum/preference_editor/mind_body
	key = "mind_body"
	category = "mind_body"
	sort_order = 20
	display_name = "Mind & Body"
	pref_keys = list("body_perks", "mind_perks", "age")

/// The wire shape of /datum/preference_editor/mind_body's build_ui_data() (an empty assoc list encodes as [] in JSON).
UI_SCHEMA(pref_editor_mind_body, row(age = num(), body_pool = num(), body_spent = num(), mind_pool = num(), mind_spent = num(), spent_by_cat = map_of(schema_text(), num()), body_perks = list_of(schema_text()), mind_perks = list_of(schema_text())))
/// ...and of its build_ui_static_data().
UI_SCHEMA(pref_editor_mind_body_static, row(categories = map_of(schema_text(), row(id = schema_text(), name = schema_text(), description = schema_text(), color = schema_text(), icon = nullable(schema_text()), type = enum(list("body", "mind")))), trees = map_of(schema_text(), row(id = schema_text(), name = schema_text(), description = schema_text(), color = nullable(schema_text()), icon = nullable(schema_text()), category = schema_text(), perks = list_of(schema_text()))), perks = map_of(schema_text(), row(name = schema_text(), desc = schema_text(), icon = schema_text(), cost = num(), perk_kind = enum(list("body", "mind")), category = schema_text(), tree = schema_text(), requires = list_of(schema_text()), sort_priority = num(), tree_x = nullable(num()), tree_y = nullable(num())))))

/datum/preference_editor/mind_body/build_ui_data(datum/preferences/preferences)
	var/age = preferences.read_preference(/datum/preference/numeric/human/age) || 18
	var/list/body_perks = preferences.read_preference(/datum/preference/typed_list/body_perks) || list()
	var/list/mind_perks = preferences.read_preference(/datum/preference/typed_list/mind_perks) || list()

	return list(
		"age" = age,
		"body_pool" = body_pool_for_age(age),
		"body_spent" = body_total_spent(preferences),
		"mind_pool" = mind_pool_for_age(age),
		"mind_spent" = mind_total_spent(preferences),
		// Informational per-category spend for the chip badges.
		"spent_by_cat" = spent_by_category(preferences),
		"body_perks" = paths_as_text(body_perks),
		"mind_perks" = paths_as_text(mind_perks),
	)

/datum/preference_editor/mind_body/build_ui_static_data(datum/preferences/preferences)
	var/list/categories /*: list(text = list(text = text)) */ = list()
	for(var/cat_id in GLOB.perk_categories)
		var/datum/perk_category/C = GLOB.perk_categories[cat_id]
		categories[cat_id] = list(
			"id" = C.id,
			"name" = C.display_name,
			"description" = C.description,
			"color" = C.color,
			"icon" = C.icon_name,
			"type" = C.category_type,
		)

	var/list/trees /*: list(text = list(text = list(num)|list(text)|null|text)) */ = list()
	for(var/tree_id in GLOB.perk_trees)
		var/datum/perk_tree/T = GLOB.perk_trees[tree_id]
		var/list/perk_paths /*: list(text) */ = list()
		if(islist(T.perks))
			for(var/path in T.perks)
				perk_paths += "[path]"
		trees[tree_id] = list(
			"id" = T.id,
			"name" = T.display_name,
			"description" = T.description,
			"color" = T.color,
			"icon" = T.icon_name,
			"category" = T.category,
			"perks" = perk_paths,
		)

	var/list/perks /*: list(text = list(text = list(text)|null|num|text)) */ = list()
	for(var/path in GLOB.all_perks)
		var/datum/perk/P = GLOB.all_perks[path]
		var/list/requires_text /*: list(text) */ = list()
		if(LAZYLEN(P.requires))
			for(var/req in P.requires)
				requires_text += "[req]"
		perks["[path]"] = list(
			"name" = P.name,
			"desc" = P.desc,
			"icon" = P.icon_name,
			"cost" = P.cost,
			"perk_kind" = P.perk_kind,
			"category" = P.category,
			"tree" = P.tree,
			"requires" = requires_text,
			"sort_priority" = P.sort_priority,
			"tree_x" = isnull(P.tree_x) ? null : P.tree_x,
			"tree_y" = isnull(P.tree_y) ? null : P.tree_y,
		)

	return list(
		"categories" = categories,
		"trees" = trees,
		"perks" = perks,
	)

/datum/preference_editor/mind_body/proc/ui_act_add_perk(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	var/perk_path = params["perk_path"]
	if(!perk_path)
		return PREF_UPDATE_REJECTED
	var/datum/perk/P = GLOB.all_perks?[perk_path]
	if(!P)
		return PREF_UPDATE_REJECTED
	var/list_type = perk_list_type_for(P)
	if(!list_type)
		return PREF_UPDATE_REJECTED
	var/list/current = preferences.read_preference(list_type) || list()
	if(perk_path in current)
		return PREF_UPDATE_UNCHANGED
	current += perk_path
	preferences.update_preference_by_type(list_type, current)
	return PREF_UPDATE_ACCEPTED

/datum/preference_editor/mind_body/proc/ui_act_remove_perk(mob/user, list/params /*: list(text = json) */, datum/preferences/preferences, datum/tgui_state/state, action as text) as num
	var/perk_path = params["perk_path"]
	if(!perk_path)
		return PREF_UPDATE_REJECTED
	var/datum/perk/P = GLOB.all_perks?[perk_path]
	if(!P)
		return PREF_UPDATE_REJECTED
	var/list_type = perk_list_type_for(P)
	if(!list_type)
		return PREF_UPDATE_REJECTED
	var/list/current = preferences.read_preference(list_type) || list()
	if(!(perk_path in current))
		return PREF_UPDATE_UNCHANGED
	current -= perk_path
	preferences.update_preference_by_type(list_type, current)
	return PREF_UPDATE_ACCEPTED

/datum/preference_editor/mind_body/proc/perk_list_type_for(datum/perk/P) /*returns: path*/
	switch(P.perk_kind)
		if(PERK_KIND_BODY)
			return /datum/preference/typed_list/body_perks
		if(PERK_KIND_MIND)
			return /datum/preference/typed_list/mind_perks

/datum/preference_editor/mind_body/proc/paths_as_text(list/paths /*: list(path) */) as /list /*returns: list(text)*/
	var/list/out /*: list(text) */ = list()
	for(var/p in paths)
		out += "[p]"
	return out

/// /datum/preference_editor/mind_body's actions (the character setup window's "editor_action" messages): each one's arguments go through their schemas first.
/datum/preference_editor/mind_body/handle_action(datum/preferences/preferences, action as text, list/params /*: list(text = json) */, mob/user)
	var/list/typed
	switch(action)
		if("add_perk")
			typed = payload_args(src, params, list("perk_path" = schema_path(/datum)))
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_add_perk(user, typed, preferences, null, action)
		if("remove_perk")
			typed = payload_args(src, params, list("perk_path" = schema_path(/datum)))
			if(!typed)
				return PREF_UPDATE_REJECTED
			before_action(preferences, user, action)
			return ui_act_remove_perk(user, typed, preferences, null, action)
	return ..()
