// Self contained file for all things TGUI

/// The window theme: none for a PDA in the open (a silicon's PDA takes its chassis theme, /obj/item/pda/ai).
/obj/item/pda/ui_static_data(datum/act/eval/A)
	. = ..()
	.["theme"] = null

/obj/item/pda/ui_data(datum/act/eval/A)
	var/list/data = list()
	data["owner"] = owner
	data["ownjob"] = ownjob
	data["useRetro"] = retro_mode
	data["touch_silent"] = touch_silent
	var/list/merged_1 = ui_data_obj_item_pda(A.actor, null, null)
	if(islist(merged_1))
		for(var/merged_key_1 in merged_1)
			data[merged_key_1] = merged_1[merged_key_1]
	return data

/// /obj/item/pda's window data.
/obj/item/pda/proc/ui_data_obj_item_pda(mob/user, datum/tgui/ui, datum/tgui_state/state) as /list /*returns: list(text = list(text = num|text)|null|num|text)*/
	var/list/data /*: list(text = list(text = num|text)|null|num|text) */ = list()


	// update list of shortcuts, only if they changed
	if(!length(shortcut_cache))
		set_shortcut_cache(list())
		set_shortcut_cat_order(list())
		var/prog_list = programs.Copy()
		if(cartridge)
			if(length(cartridge.programs)) prog_list |= cartridge.programs

		for(var/datum/data/pda/P as anything in prog_list)

			if(P.hidden)
				continue
			var/list/cat
			if(P.category in shortcut_cache)
				cat = LAZYACCESS(shortcut_cache, P.category)
			else
				cat = list()
				set_shortcut_cache_at(P.category, cat)
				add_shortcut_cat_order(P.category)
			cat |= list(list(name = P.name, icon = P.icon, notify_icon = P.notify_icon, ref = handle_of(P)))

		// force the order of a few core categories
		set_shortcut_cat_order(list("General") \
			+ sortList((shortcut_cat_order || list()) - list("General", "Scanners", "Utilities")) \
			+ list("Scanners", "Utilities"))

	data["idInserted"] = (id ? 1 : 0)
	data["idLink"] = (id ? text("[id.registered_name], [id.assignment]") : "--------")


	data["cartridge_name"] = cartridge ? cartridge.name : ""
	data["pen"] = locate_within(src, /obj/item/pen) ? TRUE : FALSE
	data["stationTime"] = stationtime2text() //worldtime2stationtime(world.time) // Aaa which fucking one is canonical there's SO MANY

	var/datum/data/pda/app/app = current_app()
	if(!app) // a PDA with no app open (a multicaster before its apps are made) shows the home frame
		return data
	data["app"] = list(
		"name" = app.title,
		"icon" = app.icon,
		"template" = app.template,
		"has_back" = app.has_back,
		"is_home" = FALSE)

	app.update_ui(user, data)

	return data

/// Every button pressed in the PDA's window, its own and its apps': the touch leaves a print and clicks (interface(pressed =)).
/obj/item/pda/proc/pda_pressed(mob/actor, action) as null
	add_fingerprint(actor)
	if(!touch_silent)
		play_sfx(src, SFX_MACHINES_PDA_CLICK)
	if((honkamt > 0) && (prob(60)))//For clown virus.
		honkamt--
		play_sfx(loc, SFX_ITEMS_BIKEHORN, 0.6)

/obj/item/pda/proc/ui_act_home(datum/act/op/A) as num
	. = TRUE
	var/datum/data/pda/app/main_menu/A2 = find_program(/datum/data/pda/app/main_menu)
	if(A2)
		start_program(A2)

/obj/item/pda/proc/ui_act_startprogram(datum/act/op/A, program /*: /datum/data/pda/app */) as num
	. = TRUE
	if(program)
		var/datum/data/pda/app/A2 = program
		if(A2)
			start_program(A2)

/obj/item/pda/proc/ui_act_eject(datum/act/op/A) as num
	. = TRUE
	if(!isnull(cartridge))
		var/turf/T = loc
		if(ismob(T))
			T = T.loc
		var/obj/item/cartridge/C = cartridge
		C.forceMove(T)
		if(scanmode() in C.programs)
			rel_clear(src, nameof(/obj/item/pda::scanmode))
		if(current_app() in C.programs)
			start_program(find_program(/datum/data/pda/app/main_menu))
		if(C.radio)
			rel_clear(C.radio, nameof(/obj/item/radio/integrated::hostpda))
		for(var/datum/data/pda/P in notifying_programs)
			if(P in C.programs)
				P.unnotify()
		rel_take(src, nameof(/obj/item/pda::cartridge))
		update_shortcuts()
		// Held or worn, the cartridge comes out into a free hand (what the old Remove cartridge verb did).
		if(ismob(loc))
			var/mob/holder = loc
			holder.put_in_hands(C)
		to_chat(A.actor, span_notice("You remove \the [C] from \the [src]."))
		play_sfx(src, SFX_MACHINES_ID_SWIPE, 2)

/obj/item/pda/proc/ui_act_authenticate(datum/act/op/A) as num
	var/mob/user = A.actor
	. = TRUE
	id_check(user, 1)

/obj/item/pda/proc/ui_act_retro(datum/act/op/A) as num
	. = TRUE
	set_retro_mode(!retro_mode)

/obj/item/pda/proc/ui_act_touchsounds(datum/act/op/A) as num
	. = TRUE
	set_touch_silent(!touch_silent)

/obj/item/pda/proc/ui_act_ringtone(datum/act/op/A) as num
	var/mob/user = A.actor
	. = TRUE
	return set_ringtone(user)
