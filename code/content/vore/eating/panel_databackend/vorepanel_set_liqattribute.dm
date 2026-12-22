// liquid belly procs
/datum/vore_look/proc/liq_b_show_liq(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	if(!vore_selected_of(host()).show_liquids)
		vore_selected_of(host()).set_show_liquids(1)
		to_chat(user,span_warning("Your [lowertext(vore_selected_of(host()).name)] now has liquid options."))
	else
		vore_selected_of(host()).set_show_liquids(0)
		to_chat(user,span_warning("Your [lowertext(vore_selected_of(host()).name)] no longer has liquid options."))
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_liq_reagent_gen_cost_limit(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/new_limit = params["val"]
	if(!isnum(new_limit))
		return FALSE
	vore_selected_of(host()).set_reagent_gen_cost_limit(CLAMP(new_limit, 0, 100))
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_liq_reagent_gen(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	if(!vore_selected_of(host()).reagentbellymode) //liquid container adjustments and interactions.
		vore_selected_of(host()).set_reagentbellymode(1)
		to_chat(user,span_warning("Your [lowertext(vore_selected_of(host()).name)] now has interactions which can produce liquids."))
	else //Doesnt produce liquids
		vore_selected_of(host()).set_reagentbellymode(0)
		to_chat(user,span_warning("Your [lowertext(vore_selected_of(host()).name)] wont produce liquids, liquids already in your [lowertext(vore_selected_of(host()).name)] must be emptied out or removed with purge."))
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_liq_reagent_type(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/new_reagent = params["val"]
	var/obj/belly/selected_belly = vore_selected_of(host())
	if(!(new_reagent in selected_belly.reagent_choices_table()))
		return FALSE

	vore_selected_of(host()).set_reagent_chosen(new_reagent)
	selected_belly.ReagentSwitch() // For changing variables when a new reagent is chosen
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_liq_reagent_name(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/new_name = params["val"]

	if(length(new_name) > BELLIES_NAME_MAX || length(new_name) < BELLIES_NAME_MIN)
		tgui_alert_async(user, "Entered name length invalid (must be longer than [BELLIES_NAME_MIN], no longer than [BELLIES_NAME_MAX]).","Error")
		return FALSE

	vore_selected_of(host()).set_reagent_name(new_name)
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_liq_reagent_transfer_verb(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/new_verb = params["val"]

	if(length(new_verb) > BELLIES_NAME_MAX || length(new_verb) < BELLIES_NAME_MIN)
		tgui_alert_async(user, "Entered verb length invalid (must be longer than [BELLIES_NAME_MIN], no longer than [BELLIES_NAME_MAX]).","Error")
		return FALSE

	vore_selected_of(host()).set_reagent_transfer_verb(new_verb)
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_liq_reagent_nutri_rate(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	vore_selected_of(host()).set_gen_time_display(params["val"])
	switch(vore_selected_of(host()).gen_time_display)
		if("10 minutes")
			vore_selected_of(host()).gen_time = 0
		if("30 minutes")
			vore_selected_of(host()).gen_time = 2
		if("1 hour")
			vore_selected_of(host()).gen_time = 5
		if("3 hours")
			vore_selected_of(host()).gen_time = 17
		if("6 hours")
			vore_selected_of(host()).gen_time = 35
		if("12 hours")
			vore_selected_of(host()).gen_time = 71
		if("24 hours")
			vore_selected_of(host()).gen_time = 143
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_liq_reagent_capacity(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/new_custom_vol = params["val"]
	if(!isnum(new_custom_vol))
		return FALSE
	vore_selected_of(host()).set_custom_max_volume(CLAMP(new_custom_vol, 10, 300))
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_liq_sloshing(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	if(!vore_selected_of(host()).vorefootsteps_sounds)
		vore_selected_of(host()).set_vorefootsteps_sounds(1)
		to_chat(user,span_warning("Your [lowertext(vore_selected_of(host()).name)] can now make sounds when you walk around depending on how full you are."))
	else
		vore_selected_of(host()).set_vorefootsteps_sounds(0)
		to_chat(user,span_warning("Your [lowertext(vore_selected_of(host()).name)] wont make any liquid sounds no matter how full it is."))
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_liq_reagent_addons(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/reagent_toggle_addon = params["val"]
	if(!reagent_toggle_addon)
		return FALSE
	var/obj/belly/selected_belly = vore_selected_of(host())
	selected_belly.set_reagent_mode_flags(selected_belly.reagent_mode_flags ^ selected_belly.reagent_mode_flag_list_table()[reagent_toggle_addon])
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_liquid_overlay(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	if(!vore_selected_of(host()).liquid_overlay)
		vore_selected_of(host()).set_liquid_overlay(1)
		to_chat(user,span_warning("Your [lowertext(vore_selected_of(host()).name)] now has liquid overlay enabled."))
	else
		vore_selected_of(host()).set_liquid_overlay(0)
		to_chat(user,span_warning("Your [lowertext(vore_selected_of(host()).name)] no longer has liquid overlay enabled."))
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_max_liquid_level(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/new_max_liquid_level = params["val"]
	if(!isnum(new_max_liquid_level))
		return FALSE
	vore_selected_of(host()).set_max_liquid_level(CLAMP(new_max_liquid_level, 0, 100))
	vore_selected_of(host()).update_internal_overlay()
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_custom_reagentcolor(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/newcolor = sanitize_hexcolor(lowertext(params["val"]))
	if(newcolor)
		vore_selected_of(host()).set_custom_reagentcolor(newcolor)
	else
		vore_selected_of(host()).set_custom_reagentcolor(null)
	vore_selected_of(host()).update_internal_overlay()
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_custom_reagentalpha(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/newalpha = params["val"]
	if(!isnum(newalpha))
		return FALSE
	if(newalpha)
		vore_selected_of(host()).set_custom_reagentalpha(CLAMP(newalpha, 0, 255))
	else
		vore_selected_of(host()).set_custom_reagentalpha(null)
	vore_selected_of(host()).update_internal_overlay()
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_reagent_touches(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	if(!vore_selected_of(host()).reagent_touches)
		vore_selected_of(host()).set_reagent_touches(1)
		to_chat(user,span_warning("Your [lowertext(vore_selected_of(host()).name)] will now apply reagents to creatures when digesting."))
	else
		vore_selected_of(host()).set_reagent_touches(0)
		to_chat(user,span_warning("Your [lowertext(vore_selected_of(host()).name)] will no longer apply reagents to creatures when digesting."))
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_mush_overlay(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	if(!vore_selected_of(host()).mush_overlay)
		vore_selected_of(host()).set_mush_overlay(1)
		to_chat(user,span_warning("Your [lowertext(vore_selected_of(host()).name)] now has fullness overlay enabled."))
	else
		vore_selected_of(host()).set_mush_overlay(0)
		to_chat(user,span_warning("Your [lowertext(vore_selected_of(host()).name)] no longer has fullness overlay enabled."))
	vore_selected_of(host()).update_internal_overlay()
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_mush_color(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/newcolor = sanitize_hexcolor(lowertext(params["val"]))
	if(newcolor)
		vore_selected_of(host()).set_mush_color(newcolor)
		vore_selected_of(host()).update_internal_overlay()
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_mush_alpha(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/newalpha = params["val"]
	if(!isnum(newalpha))
		return FALSE
	vore_selected_of(host()).set_mush_alpha(CLAMP(newalpha, 0, 255))
	vore_selected_of(host()).update_internal_overlay()
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_max_mush(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/new_max_mush = params["val"]
	if(!isnum(new_max_mush))
		return FALSE
	vore_selected_of(host()).set_max_mush(CLAMP(new_max_mush, 0, 6000))
	vore_selected_of(host()).update_internal_overlay()
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_min_mush(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/new_min_mush = params["val"]
	if(!isnum(new_min_mush))
		return FALSE
	vore_selected_of(host()).set_min_mush(CLAMP(new_min_mush, 0, 100))
	vore_selected_of(host()).update_internal_overlay()
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_item_mush_val(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/new_item_mush_val = params["val"]
	if(!isnum(new_item_mush_val))
		return FALSE
	vore_selected_of(host()).set_item_mush_val(CLAMP(new_item_mush_val, 0, 1000))
	vore_selected_of(host()).update_internal_overlay()
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_metabolism_overlay(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	if(!vore_selected_of(host()).metabolism_overlay)
		vore_selected_of(host()).set_metabolism_overlay(1)
		to_chat(user,span_warning("Your [lowertext(vore_selected_of(host()).name)] now has ingested metabolism overlay enabled."))
	else
		vore_selected_of(host()).set_metabolism_overlay(0)
		to_chat(user,span_warning("Your [lowertext(vore_selected_of(host()).name)] no longer has ingested metabolism overlay enabled."))
	vore_selected_of(host()).update_internal_overlay()
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_metabolism_mush_ratio(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/new_metabolism_mush_ratio = params["val"]
	if(!isnum(new_metabolism_mush_ratio))
		return FALSE
	vore_selected_of(host()).set_metabolism_mush_ratio(CLAMP(new_metabolism_mush_ratio, 0, 500))
	vore_selected_of(host()).update_internal_overlay()
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_max_ingested(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/new_max_ingested = params["val"]
	if(!isnum(new_max_ingested))
		return FALSE
	vore_selected_of(host()).set_max_ingested(CLAMP(new_max_ingested, 0, 6000))
	vore_selected_of(host()).update_internal_overlay()
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_custom_ingested_color(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/newcolor = sanitize_hexcolor(lowertext(params["val"]))
	if(newcolor)
		vore_selected_of(host()).set_custom_ingested_color(newcolor)
	else
		vore_selected_of(host()).set_custom_ingested_color(null)
	vore_selected_of(host()).update_internal_overlay()
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_custom_ingested_alpha(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	var/newalpha = params["val"]
	if(!isnum(newalpha))
		return FALSE
	vore_selected_of(host()).set_custom_ingested_alpha(newalpha)
	vore_selected_of(host()).update_internal_overlay()
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/datum/vore_look/proc/liq_b_liq_purge(mob/user, list/params /*: list(text = json) */, extra /*: /datum/tgui */) as num
	vore_selected_of(host()).reagents.clear_reagents()
	. = TRUE
	if(.)
		set_unsaved_changes(TRUE)

/// /datum/vore_look's "liq" sub-actions (a nested message its window op routes): each one's arguments go through their schemas first.
/datum/vore_look/proc/liq_subaction(action as text, list/data /*: list(text = json) */, mob/user, extra /*: /datum/tgui */) as num
	switch(action)
		if("b_show_liq")
			return liq_b_show_liq(user, list(), extra)
		if("b_liq_reagent_gen_cost_limit")
			var/list/typed /*: list(text = null|num) */ = payload_args(src, data, list("val" = num()))
			return typed ? liq_b_liq_reagent_gen_cost_limit(user, typed, extra) : FALSE
		if("b_liq_reagent_gen")
			return liq_b_liq_reagent_gen(user, list(), extra)
		if("b_liq_reagent_type")
			var/list/typed /*: list(text = null|text) */ = payload_args(src, data, list("val" = schema_text(4096)))
			return typed ? liq_b_liq_reagent_type(user, typed, extra) : FALSE
		if("b_liq_reagent_name")
			var/list/typed /*: list(text = null|text) */ = payload_args(src, data, list("val" = schema_text(4096)))
			return typed ? liq_b_liq_reagent_name(user, typed, extra) : FALSE
		if("b_liq_reagent_transfer_verb")
			var/list/typed /*: list(text = null|text) */ = payload_args(src, data, list("val" = schema_text(4096)))
			return typed ? liq_b_liq_reagent_transfer_verb(user, typed, extra) : FALSE
		if("b_liq_reagent_nutri_rate")
			var/list/typed /*: list(text = null|text) */ = payload_args(src, data, list("val" = schema_text(4096)))
			return typed ? liq_b_liq_reagent_nutri_rate(user, typed, extra) : FALSE
		if("b_liq_reagent_capacity")
			var/list/typed /*: list(text = null|num) */ = payload_args(src, data, list("val" = num()))
			return typed ? liq_b_liq_reagent_capacity(user, typed, extra) : FALSE
		if("b_liq_sloshing")
			return liq_b_liq_sloshing(user, list(), extra)
		if("b_liq_reagent_addons")
			var/list/typed /*: list(text = null|text) */ = payload_args(src, data, list("val" = schema_text(4096)))
			return typed ? liq_b_liq_reagent_addons(user, typed, extra) : FALSE
		if("b_liquid_overlay")
			return liq_b_liquid_overlay(user, list(), extra)
		if("b_max_liquid_level")
			var/list/typed /*: list(text = null|num) */ = payload_args(src, data, list("val" = num()))
			return typed ? liq_b_max_liquid_level(user, typed, extra) : FALSE
		if("b_custom_reagentcolor")
			var/list/typed /*: list(text = null|text) */ = payload_args(src, data, list("val" = schema_text(4096)))
			return typed ? liq_b_custom_reagentcolor(user, typed, extra) : FALSE
		if("b_custom_reagentalpha")
			var/list/typed /*: list(text = null|num) */ = payload_args(src, data, list("val" = num()))
			return typed ? liq_b_custom_reagentalpha(user, typed, extra) : FALSE
		if("b_reagent_touches")
			return liq_b_reagent_touches(user, list(), extra)
		if("b_mush_overlay")
			return liq_b_mush_overlay(user, list(), extra)
		if("b_mush_color")
			var/list/typed /*: list(text = null|text) */ = payload_args(src, data, list("val" = schema_text(4096)))
			return typed ? liq_b_mush_color(user, typed, extra) : FALSE
		if("b_mush_alpha")
			var/list/typed /*: list(text = null|num) */ = payload_args(src, data, list("val" = num()))
			return typed ? liq_b_mush_alpha(user, typed, extra) : FALSE
		if("b_max_mush")
			var/list/typed /*: list(text = null|num) */ = payload_args(src, data, list("val" = num()))
			return typed ? liq_b_max_mush(user, typed, extra) : FALSE
		if("b_min_mush")
			var/list/typed /*: list(text = null|num) */ = payload_args(src, data, list("val" = num()))
			return typed ? liq_b_min_mush(user, typed, extra) : FALSE
		if("b_item_mush_val")
			var/list/typed /*: list(text = null|num) */ = payload_args(src, data, list("val" = num()))
			return typed ? liq_b_item_mush_val(user, typed, extra) : FALSE
		if("b_metabolism_overlay")
			return liq_b_metabolism_overlay(user, list(), extra)
		if("b_metabolism_mush_ratio")
			var/list/typed /*: list(text = null|num) */ = payload_args(src, data, list("val" = num()))
			return typed ? liq_b_metabolism_mush_ratio(user, typed, extra) : FALSE
		if("b_max_ingested")
			var/list/typed /*: list(text = null|num) */ = payload_args(src, data, list("val" = num()))
			return typed ? liq_b_max_ingested(user, typed, extra) : FALSE
		if("b_custom_ingested_color")
			var/list/typed /*: list(text = null|text) */ = payload_args(src, data, list("val" = schema_text(4096)))
			return typed ? liq_b_custom_ingested_color(user, typed, extra) : FALSE
		if("b_custom_ingested_alpha")
			var/list/typed /*: list(text = null|num) */ = payload_args(src, data, list("val" = num()))
			return typed ? liq_b_custom_ingested_alpha(user, typed, extra) : FALSE
		if("b_liq_purge")
			return liq_b_liq_purge(user, list(), extra)
	return null
