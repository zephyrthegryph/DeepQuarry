CAPABILITIES(/datum/error_viewer)
	ref_one(nameof(back_to), /datum/error_viewer)
	op("refresh", ui_act(), then(PROC_REF(ui_act_refresh)))
	op("back", ui_act(), then(PROC_REF(ui_act_back)))
	interface("ErrorViewer", title = "Error Viewer", rights = R_ADMIN|R_DEBUG)
	ui_shape(view_kind = enum(list("cache", "source", "entry", "unknown")), title = schema_text(), back_ref = nullable(schema_text()), linear = bool(), total_runtimes = int(), total_skipped = int(), items = nullable(list_of(row(ref = schema_text(), name = schema_text(), is_skip_count = bool()))), desc = nullable(schema_text()), usr_ref = nullable(schema_text()), usr_loc_ref = nullable(schema_text()), usr_loc_x = nullable(int()), usr_loc_y = nullable(int()), usr_loc_z = nullable(int())) // items and the entry keys are sent only by the view that shows them
	op("set_mode", ui_act("set_mode", arg("mode", schema_text(4096))), then(PROC_REF(ui_act_set_mode)))
	op("navigate", ui_act("navigate", arg("ref", schema_text(4096))), then(PROC_REF(ui_act_navigate)))
	op("vv_usr", ui_act("vv_usr"), then(PROC_REF(ui_act_vv_usr)))
	op("pp_usr", ui_act("pp_usr"), then(PROC_REF(ui_act_pp_usr)))
	op("follow_usr", ui_act("follow_usr"), then(PROC_REF(ui_act_follow_usr)))
	op("vv_usr_loc", ui_act("vv_usr_loc"), then(PROC_REF(ui_act_vv_usr_loc)))
	op("jmp_usr_loc", ui_act("jmp_usr_loc"), then(PROC_REF(ui_act_jmp_usr_loc)))

// Error viewer — structured TGUI replacement for the legacy browse_to HTML chain.

/datum/error_viewer
	/// "organized" | "linear" — only meaningful when viewing the error_cache.
	var/linear = FALSE as num
	/// Backwards-navigation target for the panel.
	var/tmp/datum/error_viewer/back_to

/datum/error_viewer/browse_to(client/user, html /*: text */)
	// body is now a TGUI panel; the legacy html arg is ignored.
	if(!user)
		return
	tgui_interact(user.mob)

/datum/error_viewer/ui_opening(mob/user, datum/tgui/ui)
	ensure_back_pointer()

/datum/error_viewer/proc/ensure_back_pointer() as null
	return

/datum/error_viewer/error_source/ensure_back_pointer()
	if(!back_to())
		rel_set(src, nameof(back_to), GLOB.error_cache)

/datum/error_viewer/error_entry/ensure_back_pointer()
	if(!back_to())
		rel_set(src, nameof(back_to), error_source())

/datum/error_viewer/proc/pack_link_ref(datum/error_viewer/EV) as text
	if(!EV)
		return null
	return "[REF(EV)]"

/datum/error_viewer/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["title"] = name
	var/list/merged_1 /*: list(text = null|num|text) */ = ui_data_datum_error_viewer(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /datum/error_viewer's window data.
/datum/error_viewer/proc/ui_data_datum_error_viewer(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = null|num|text)*/
	var/list/data /*: list(text = null|num|text) */ = list()
	data["view_kind"] = "unknown"
	data["back_ref"] = pack_link_ref(back_to())
	data["linear"] = !!linear
	data["total_runtimes"] = GLOB.total_runtimes
	data["total_skipped"] = GLOB.total_runtimes_skipped
	return data

/datum/error_viewer/error_cache/ui_data(datum/act/eval/A)
	var/list/data = ..()
	var/list/merged_1 /*: list(text = list(list(text = num|text))|text) */ = ui_data_datum_error_viewer_error_cache(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /datum/error_viewer/error_cache's window data.
/datum/error_viewer/error_cache/proc/ui_data_datum_error_viewer_error_cache(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = list(list(text = num|text))|text)*/
	var/list/data /*: list(text = list(list(text = num|text))|text) */ = list()
	data["view_kind"] = "cache"
	var/list/items /*: list(list(text = num|text)) */ = list()
	if(!linear)
		var/datum/error_viewer/error_source/error_source
		for(var/erroruid in error_sources)
			error_source = LAZYACCESS(error_sources, erroruid)
			items += list(list(
				"ref" = "[REF(error_source)]",
				"name" = error_source.name,
				"is_skip_count" = FALSE,
			))
	else
		for(var/datum/error_viewer/error_entry/error_entry in errors)
			items += list(list(
				"ref" = "[REF(error_entry)]",
				"name" = error_entry.name,
				"is_skip_count" = !!error_entry.is_skip_count,
			))
	data["items"] = items
	return data

/datum/error_viewer/error_source/ui_data(datum/act/eval/A)
	var/list/data = ..()
	var/list/merged_1 /*: list(text = list(list(text = num|text))|text) */ = ui_data_datum_error_viewer_error_source(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /datum/error_viewer/error_source's window data.
/datum/error_viewer/error_source/proc/ui_data_datum_error_viewer_error_source(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = list(list(text = num|text))|text)*/
	var/list/data /*: list(text = list(list(text = num|text))|text) */ = list()
	data["view_kind"] = "source"
	var/list/items /*: list(list(text = num|text)) */ = list()
	for(var/datum/error_viewer/error_entry/error_entry in errors)
		items += list(list(
			"ref" = "[REF(error_entry)]",
			"name" = error_entry.name,
			"is_skip_count" = !!error_entry.is_skip_count,
		))
	data["items"] = items
	return data

/datum/error_viewer/error_entry/ui_data(datum/act/eval/A)
	var/list/data = ..()
	data["desc"] = desc
	var/list/merged_1 /*: list(text = null|num|text) */ = ui_data_datum_error_viewer_error_entry(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /datum/error_viewer/error_entry's window data.
/datum/error_viewer/error_entry/proc/ui_data_datum_error_viewer_error_entry(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = null|num|text)*/
	var/list/data /*: list(text = null|num|text) */ = list()
	data["view_kind"] = "entry"
	data["usr_ref"] = usr_ref || null
	data["usr_loc_ref"] = usr_loc() ? "[REF(usr_loc())]" : null
	if(usr_loc())
		data["usr_loc_x"] = usr_loc().x
		data["usr_loc_y"] = usr_loc().y
		data["usr_loc_z"] = usr_loc().z
	return data

/datum/error_viewer/proc/ui_act_refresh(datum/act/op/A) as num
	SStgui.update_uis(src)
	return OP_OK

/datum/error_viewer/proc/ui_act_set_mode(datum/act/op/A, mode as text) as num
	set_linear("[mode]" == "linear")
	return TRUE

/datum/error_viewer/proc/ui_act_navigate(datum/act/op/A, ref_arg as text) as num
	var/mob/user = A.actor
	var/ref = "[ref_arg]"
	var/datum/error_viewer/EV = locate(ref)
	if(istype(EV))
		rel_set(EV, nameof(/datum/error_viewer::back_to), src)
		EV.set_linear(linear)
		EV.tgui_interact(user)
	return TRUE

/datum/error_viewer/proc/ui_act_back(datum/act/op/A) as num
	if(back_to())
		back_to().tgui_interact(A.actor)
	return OP_OK

/datum/error_viewer/proc/ui_act_vv_usr(datum/act/op/A) as num
	var/mob/user = A.actor
	if(istype(src, /datum/error_viewer/error_entry))
		var/datum/error_viewer/error_entry/E = src
		if(E.usr_ref)
			user.client?.vv_topic(list("Vars" = E.usr_ref), TRUE)
	return TRUE

/datum/error_viewer/proc/ui_act_pp_usr(datum/act/op/A) as num
	var/mob/user = A.actor
	if(istype(src, /datum/error_viewer/error_entry))
		var/datum/error_viewer/error_entry/E = src
		if(E.usr_ref)
			user.client?.admin_datum()?.topic_internal(user, list("_src_" = "holder", "adminplayeropts" = E.usr_ref))
	return TRUE

/datum/error_viewer/proc/ui_act_follow_usr(datum/act/op/A) as num
	var/mob/user = A.actor
	if(istype(src, /datum/error_viewer/error_entry))
		var/datum/error_viewer/error_entry/E = src
		if(E.usr_ref)
			user.client?.admin_datum()?.topic_internal(user, list("_src_" = "holder", "adminplayerobservefollow" = E.usr_ref))
	return TRUE

/datum/error_viewer/proc/ui_act_vv_usr_loc(datum/act/op/A) as num
	var/mob/user = A.actor
	if(istype(src, /datum/error_viewer/error_entry))
		var/datum/error_viewer/error_entry/E = src
		if(E.usr_loc())
			var/ref = "[REF(E.usr_loc())]"
			user.client?.vv_topic(list("Vars" = ref), TRUE)
	return TRUE

/datum/error_viewer/proc/ui_act_jmp_usr_loc(datum/act/op/A) as num
	var/mob/user = A.actor
	if(istype(src, /datum/error_viewer/error_entry))
		var/datum/error_viewer/error_entry/E = src
		if(E.usr_loc())
			user.client?.admin_datum()?.topic_internal(user, list("_src_" = "holder", "adminplayerobservecoodjump" = "1", "X" = "[E.usr_loc().x]", "Y" = "[E.usr_loc().y]", "Z" = "[E.usr_loc().z]"))
	return TRUE

/// The back_to this refers to (a relation view: null once that is deleted).
/datum/error_viewer/proc/back_to() as /datum/error_viewer
	return back_to
