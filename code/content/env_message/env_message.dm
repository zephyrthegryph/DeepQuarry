
/obj/effect/env_message
	name = "Env message"
	icon = 'icons/effects/env_message.dmi'
	icon_state = "env_message"
	plane = PLANE_LIGHTING_ABOVE
	mouse_opacity = TRUE
	anchored = TRUE
	var/list/message_list //: list(text = text)
	var/combined_message = DEVELOPER_WARNING_NAME as text

REGISTRY_MEMBERSHIP(/obj/effect/env_message, REGISTRY_ENV_MESSAGES)

/obj/effect/env_message/examine(mob/user)
	. = ..()
	for(var/entry in visible_entries(user))
		. += entry

/// The public aggregate stays anonymous. Check rights for each viewer, including on hover.
/obj/effect/env_message/proc/visible_entries(mob/user) as /list /*returns: list(null|text)*/
	var/list/entries /*: list(null|text) */ = list()
	var/attributed = admin_can(user?.client, R_ADMIN|R_MOD|R_EVENT|R_FUN)
	for(var/tckey in message_list)
		var/body = LAZYACCESS(message_list, tckey)
		entries += attributed ? "<b>Author: [html_encode(tckey)]</b> - [body]" : body
	return entries

/// Rebuild on submit so a changed entry cannot be deleted through an old prompt.
/obj/effect/env_message/proc/moderation_label(tckey as text) as text
	return "([x], [y], [z]) [tckey] - [LAZYACCESS(message_list, tckey)]"

/obj/effect/env_message/proc/add_message(tckey as text, message as text) as null
	LAZYSET(message_list, tckey, message)
	update_message()

/obj/effect/env_message/proc/remove_message(tckey as text) as null
	LAZYREMOVE(message_list, tckey)
	if(!length(message_list))
		consume(src)
	else
		update_message()

/obj/effect/env_message/proc/update_message() as null
	combined_message = ""
	var/count = 0
	for(var/tckey in message_list)
		combined_message += LAZYACCESS(message_list, tckey)
		count++
		if(!(count == length(message_list)))
			combined_message += "<br><br>"

CAPABILITIES(/obj/effect/env_message)
	tooltip(PROC_REF(env_message_tooltip))

/// The tooltip the hovering mob sees (tooltip(), code/engine/lifeforms/input.dm): the message, untitled.
/obj/effect/env_message/proc/env_message_tooltip(mob/user) as /list /*returns: list(null|text)*/
	return list(null, jointext(visible_entries(user), "<br><br>"))

/proc/clear_env_message(tckey as text) as null
	for(var/obj/effect/env_message/EM in REGISTRY_MEMBERS(REGISTRY_ENV_MESSAGES))
		if(tckey in EM.message_list)
			EM.remove_message(tckey)

/mob/living/proc/create_env_message() as null
	set name = "Create Env Message"
	set desc = "Create an ooc message in the environment for other players to see."

	return environment_create_stage(list())

/mob/living/proc/environment_create_stage(list/environment_answers) as null

	if(!istype(src) || !get_turf(src) || !src.ckey)
		return

	if(!("k74" in environment_answers))
		open_request(src, /datum/prompt/text/environment_message_review, PROC_REF(environment_create_answered), answerer = src, environment_answers = environment_answers, environment_key = "k74", question = "Type in your message. It will be displayed to players who hover over the spot where you are right now. If you already have a message somewhere, it will be removed in the process. Please refrain from abusive or deceptive messages, but otherwise, feel free to be creative!", title = "Env Message")
		return
	var/new_message = environment_answers["k74"]
	if(isnull(new_message))
		return

	if(!new_message)
		return

	clear_env_message(src.ckey)

	var/ourturf = get_turf(src)

	var/obj/effect/env_message/EM = locate_within(ourturf, /obj/effect/env_message)

	if(!EM)
		EM = new /obj/effect/env_message(ourturf)
	EM.add_message(src.ckey, new_message)

	log_game("[key_name(src)] created an Env Message: [new_message] at ([EM.x], [EM.y], [EM.z])")

/mob/living/proc/remove_env_message() as null
	set name = "Remove Env Message"
	set desc = "Remove your current env message."

	return environment_remove_stage(list())

/mob/living/proc/environment_remove_stage(list/environment_answers) as null

	if(!istype(src) || !src.ckey)
		return

	var/ourturf = get_turf(src)

	var/obj/effect/env_message/EM = locate_within(ourturf, /obj/effect/env_message)

	if(EM)
		if(!("k104" in environment_answers))
			open_request(src, /datum/prompt/choice/environment_message_review, PROC_REF(environment_remove_answered), answerer = src, environment_answers = environment_answers, environment_key = "k104", question = "Do you want to remove this env message? (Note: Selecting 'Yes' will remove other players' messages on this tile too. Please don't remove other players' messages for no reason. Use 'Only My Message' to remove yours only.)", title = "Env Message", choices = list("Yes", "Only My Message", "No"), buttons = TRUE)
			return
		var/answer = environment_answers["k104"]
		if(isnull(answer))
			return
		if(answer == "Yes")
			if(!(src.ckey in EM.message_list) || length(EM.message_list) > 1)
				log_game("[key_name(src)] deleted an Env Message that contained other players' entries at ([EM.x], [EM.y], [EM.z])")
			spent(EM)
		else if(answer == "Only My Message")
			clear_env_message(src.ckey)
	else
		if(!("k112" in environment_answers))
			open_request(src, /datum/prompt/choice/environment_message_review, PROC_REF(environment_remove_answered), answerer = src, environment_answers = environment_answers, environment_key = "k112", question = "Do you want to remove your env message?", title = "Env Message", choices = list("Yes", "No"), buttons = TRUE)
			return
		var/answer = environment_answers["k112"]
		if(isnull(answer))
			return
		if(answer == "Yes")
			clear_env_message(src.ckey)

//GM tool version

/obj/effect/env_message/admin
	name = "Map message"
	icon = 'icons/effects/env_message.dmi'
	icon_state = "env_message_red"

ADMIN_VERB(create_gm_message, R_FUN, "Map Message - Create", "Create an ooc message in the environment for other players to see.", ADMIN_CATEGORY_FUN_EVENT_KIT)
	return gm_environment_create_stage(user, list())

/datum/admin_verb/create_gm_message/proc/gm_environment_create_stage(client/user, list/environment_answers) as null
	if(!admin_can(user, R_FUN) || !user.mob || QDELETED(user.mob))
		return
	var/mob/user_mob = user.mob
	if(isnewplayer(user_mob))
		to_chat(user, span_warning("You must spawn or observe to place messages."))
		return

	if(!get_turf(user_mob))
		return

	if(!("k132" in environment_answers))
		open_request(src, /datum/prompt/text/environment_message_review, PROC_REF(gm_environment_create_answered), answerer = user.mob, environment_answers = environment_answers, environment_key = "k132", rights = R_FUN, question = "Type in your message. It will be displayed to players who hover over the spot where you are right now.", title = "Env Message")
		return
	var/new_message = environment_answers["k132"]
	if(isnull(new_message))
		return

	if(!new_message)
		return

	var/ourturf = get_turf(user_mob)

	var/obj/effect/env_message/new_env_message = locate_within(ourturf, /obj/effect/env_message)

	if(!new_env_message)
		new_env_message = new /obj/effect/env_message/admin(ourturf)
	new_env_message.add_message(user.ckey, new_message)

	log_game("[key_name(user)] created an Env Message: [new_message] at ([new_env_message.x], [new_env_message.y], [new_env_message.z])")

ADMIN_VERB(remove_gm_message, R_FUN, "Map Message - Remove", "Remove a single environment or map entry by author and location.", ADMIN_CATEGORY_FUN_EVENT_KIT)
	return gm_environment_remove_stage(user, list())

/datum/admin_verb/remove_gm_message/proc/gm_environment_remove_stage(client/user, list/environment_answers) as null
	if(!admin_can(user, R_FUN) || !user.mob || QDELETED(user.mob))
		return
	var/list/all_map_messages /*: list(null|text) */ = list()
	var/chosen_message = environment_answers["k156"]
	for(var/obj/effect/env_message/entry in REGISTRY_MEMBERS(REGISTRY_ENV_MESSAGES))
		if(QDELETED(entry))
			continue
		for(var/author in entry.message_list)
			var/label = entry.moderation_label(author)
			if(!chosen_message)
				all_map_messages += label
			else if(label == chosen_message)
				log_admin("[key_name(user)] removed an environment message by [author] at [AREACOORD(entry)].")
				log_game("[key_name(user)] removed environment message [label]")
				entry.remove_message(author)
				return
	if(chosen_message)
		to_chat(user, span_warning("That message changed or was removed. Please select it again."))
		return
	if(!length(all_map_messages))
		to_chat(user, span_warning("There are no map or env messages."))
		return
	open_request(src, /datum/prompt/choice/environment_message_review, PROC_REF(gm_environment_remove_answered), answerer = user.mob, environment_answers = environment_answers, environment_key = "k156", rights = R_FUN, question = "Which entry should be removed?", title = "Remove Map Message", choices = all_map_messages)

/mob/living/proc/environment_create_answered(datum/act/request/context) as null
	if(!context.answer)
		return
	var/datum/prompt/text/environment_message_review/ask = context.answer
	var/list/environment_answers = ask.environment_answers.Copy()
	environment_answers[ask.environment_key] = ask.value
	environment_create_stage(environment_answers)
	SStgui.update_uis(src)

/mob/living/proc/environment_remove_answered(datum/act/request/context) as null
	if(!context.answer)
		return
	var/datum/prompt/choice/environment_message_review/ask = context.answer
	var/list/environment_answers = ask.environment_answers.Copy()
	environment_answers[ask.environment_key] = ask.value
	environment_remove_stage(environment_answers)
	SStgui.update_uis(src)

/datum/admin_verb/create_gm_message/proc/gm_environment_create_answered(datum/act/request/context) as null
	if(!context.answer)
		return
	var/datum/prompt/text/environment_message_review/ask = context.answer
	var/list/environment_answers = ask.environment_answers.Copy()
	environment_answers[ask.environment_key] = ask.value
	var/client/user = context.request.answerer?.client
	if(!user)
		return
	if(environment_message_advanced_call(context.request.answerer))
		message_admins("PERMISSION ELEVATION: [key_name_admin(user)] attempted to dynamically invoke admin verb '[src.type]'.")
		return
	if(debug_only)
		log_admin("DEBUG VERB: [key_name(user)] invoked '[name]' ([src.type])")
	METRICS_EVENT(METRICS_EVENT_ADMIN_VERB, category, "[src.type]", user.ckey, name, null)
	return gm_environment_create_stage(user, environment_answers)

/datum/admin_verb/remove_gm_message/proc/gm_environment_remove_answered(datum/act/request/context) as null
	if(!context.answer)
		return
	var/datum/prompt/choice/environment_message_review/ask = context.answer
	var/list/environment_answers = ask.environment_answers.Copy()
	environment_answers[ask.environment_key] = ask.value
	var/client/user = context.request.answerer?.client
	if(!user)
		return
	if(environment_message_advanced_call(context.request.answerer))
		message_admins("PERMISSION ELEVATION: [key_name_admin(user)] attempted to dynamically invoke admin verb '[src.type]'.")
		return
	if(debug_only)
		log_admin("DEBUG VERB: [key_name(user)] invoked '[name]' ([src.type])")
	METRICS_EVENT(METRICS_EVENT_ADMIN_VERB, category, "[src.type]", user.ckey, name, null)
	return gm_environment_remove_stage(user, environment_answers)

/proc/environment_message_advanced_call(mob/actor) as num
#ifdef TESTING
	return FALSE
#else
	return (GLOB.AdminProcCaller && GLOB.AdminProcCaller == actor?.client?.ckey) || (GLOB.AdminProcCallHandler && actor == GLOB.AdminProcCallHandler)
#endif

/datum/prompt/text/environment_message_review
	timeout = 0
	recheck_on_open = TRUE
	var/list/environment_answers //: list(text = text)
	var/environment_key //: text|null

/datum/prompt/text/environment_message_review/recheck_extra()
	var/mob/admin = answerer
	if(rights && !admin_can(admin?.client, rights))
		return "no admin rights"

/datum/prompt/text/environment_message_review/normalize(given as text)
	return istext(given) ? given : null

/datum/prompt/choice/environment_message_review
	timeout = 0
	recheck_on_open = TRUE
	var/list/environment_answers //: list(text = text)
	var/environment_key //: text|null

/datum/prompt/choice/environment_message_review/recheck_extra()
	var/mob/admin = answerer
	if(rights && !admin_can(admin?.client, rights))
		return "no admin rights"
