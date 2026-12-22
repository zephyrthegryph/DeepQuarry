GENERAL_PROTECT_DATUM(/datum/admin_verb)

/**
 * This is the admin verb datum. It is used to store the verb's information and handle the verb's functionality.
 * All of this is setup for you, and you should not be defining this manually.
 * That means you reader.
 */
/datum/admin_verb
	var/id as text|null //! The ADMIN_VERB path name: the short key the verb browser and its pins use.
	var/name as text|null //! The name of the verb.
	var/description as text|null //! The description of the verb.
	var/category as text|null //! The category of the verb.
	var/permissions as num|null //! The permissions required to use the verb.
	var/visibility_flag as text|null //! The flag that determines if the verb is visible.
	var/debug_only = FALSE as num //! Set by DEBUG_VERB: only exists in DEBUG builds; every invocation is logged.
	VAR_PROTECTED/verb_path /* ! The path to the verb proc. */ //: /proc|null

// Admin verbs are singletons.
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/admin_verb)

/// Cheap classification for stat rebuilds. Resolve live lists only when opening or committing.
/datum/admin_verb/proc/button_picker() /*returns: num|path*/
	switch(type)
		if(/datum/admin_verb/Jump, /datum/admin_verb/jumptocoord, /datum/admin_verb/spawn_atom, /datum/admin_verb/release)
			return TRUE
		if(/datum/admin_verb/narrate_mob_args)
			return /datum/ask_sequence/admin_verb
		if(/datum/admin_verb/object_talk, /datum/admin_verb/sdql2_query, /datum/admin_verb/cmd_admin_droppod_spawn, /datum/admin_verb/spawn_mail, /datum/admin_verb/dsay, /datum/admin_verb/admin_aooc, /datum/admin_verb/cmd_admin_say, /datum/admin_verb/cmd_mod_say, /datum/admin_verb/cmd_event_say, /datum/admin_verb/cmd_mentor_say)
			return /datum/prompt/text
	return command_choices(FALSE) ? /datum/prompt/choice : null

/// A probe must never enumerate a registry. A real pick keeps the original objects as values.
/datum/admin_verb/proc/command_choices(resolve = TRUE as num) /*returns: num|list(text|/mob|/datum)|list(text = /datum/antagonist)|null*/
	switch(type)
		if(/datum/admin_verb/tick_report)
			return resolve ? list("Overruns only", "All ticks") : TRUE
		if(/datum/admin_verb/restart_controller)
			return resolve ? list("Kernel", "Watchdog") : TRUE
		if(/datum/admin_verb/debug_antagonist_template)
			return resolve ? antag_all_antag_types() : TRUE
		if(/datum/admin_verb/player_effects)
			return resolve ? get_mob_with_client_list() : TRUE
		if(/datum/admin_verb/cmd_admin_prison, /datum/admin_verb/cmd_admin_godmode, /datum/admin_verb/cmd_admin_animalize, /datum/admin_verb/cmd_assume_direct_control)
			return resolve ? REGISTRY_MEMBERS(REGISTRY_MOBS) : TRUE
		if(/datum/admin_verb/paralyze_mob, /datum/admin_verb/DebugContagions, /datum/admin_verb/despawn_player)
			return resolve ? REGISTRY_MEMBERS(REGISTRY_LIVING_MOBS) : TRUE
		if(/datum/admin_verb/cmd_admin_robotize, /datum/admin_verb/cmd_admin_alienize, /datum/admin_verb/cmd_admin_grantfullaccess, /datum/admin_verb/cmd_admin_dress)
			return resolve ? REGISTRY_MEMBERS(REGISTRY_HUMANS) : TRUE
		if(/datum/admin_verb/toggle_vantag_hud)
			return resolve ? REGISTRY_MEMBERS(REGISTRY_PLAYERS) : TRUE
		if(/datum/admin_verb/set_tcrystals, /datum/admin_verb/add_tcrystals)
			if(!resolve)
				return TRUE
			var/list/humans /*: list(/mob/living/carbon/human) */ = list()
			for(var/mob/living/carbon/human/H in REGISTRY_MEMBERS(REGISTRY_PLAYERS))
				humans += H
			return humans
		if(/datum/admin_verb/induce_malfunction)
			return resolve ? REGISTRY_MEMBERS(REGISTRY_EVENT_COLLECTOR_BLOCKERS) : TRUE
	return null

/datum/admin_verb/proc/open_button_picker(client/user) as num
	var/list/steps = list()
	switch(button_picker())
		if(TRUE)
			// Deferred coordinate answers need all three positional slots.
			if(type == /datum/admin_verb/jumptocoord)
				SSadmin_verbs.dynamic_invoke_verb(user, type, null, null, null)
			else if(type == /datum/admin_verb/release)
				var/obj/current = possessed_obj_of(user.mob)
				if(!current)
					to_chat(user, span_adminnotice("You are not possessing an object."))
					return FALSE
				SSadmin_verbs.dynamic_invoke_verb(user, type, current)
			else
				SSadmin_verbs.dynamic_invoke_verb(user, type, null)
			return TRUE
		if(/datum/prompt/choice)
			var/list/options = command_choices()
			if(!length(options))
				to_chat(user, span_adminnotice("[name] has no eligible choices."))
				return FALSE
			steps += list(question_step("value", /datum/prompt/choice, title = name, question = description, choices = options.Copy()))
		if(/datum/prompt/text)
			var/query = type == /datum/admin_verb/sdql2_query
			var/label = description
			if(type == /datum/admin_verb/cmd_admin_droppod_spawn || type == /datum/admin_verb/spawn_mail)
				label = "Enter a type path or part of its name."
			steps += list(question_step("value", /datum/prompt/text, title = name, question = label, encode = FALSE, multiline = query, max_len = query ? MAX_TGUI_INPUT : MAX_MESSAGE_LEN))
		if(/datum/ask_sequence/admin_verb)
			var/list/entities /*: list(/client|/datum|/file|num|path|text) */ = user.entity_narrate_holder?.entity_names
			if(!length(entities))
				to_chat(user, span_adminnotice("Use Narrate Entity (Add ref) first."))
				return FALSE
			steps += list(question_step("entity", /datum/prompt/choice, title = name, question = "Which entity?", choices = entities.Copy()))
			steps += list(question_step("mode", /datum/prompt/choice, title = name, question = "Speak or emote?", choices = list("Speak", "Emote"), buttons = TRUE))
			steps += list(question_step("value", /datum/prompt/text, title = name, question = "Enter the message.", encode = FALSE))
		else
			return FALSE
	return !istext(ask_steps(user, /datum/ask_sequence/admin_verb, steps, PROC_REF(command_answered)))

/datum/admin_verb/proc/command_answered(datum/ask_sequence/admin_verb/asked) as null
	var/client/user = asked.actor()?.client
	if(!user || !admin_holder_of(user) || SSadmin_verbs.browser_resolve(id, admin_rank_flags(user), SSadmin_verbs.visibility_flags_of(user)) != src)
		return
	var/value = asked.get("value")
	if(!value)
		return
	if(type == /datum/admin_verb/narrate_mob_args)
		var/entity = asked.get("entity")
		if(!(entity in user.entity_narrate_holder?.entity_names))
			to_chat(user, span_adminnotice("That entity is no longer available."))
			return
		SSadmin_verbs.dynamic_invoke_verb(user, type, entity, asked.get("mode"), value)
		return
	var/atom/selected = isatom(value) ? value : null
	if(button_picker() == /datum/prompt/choice && (!(value in command_choices()) || (selected && QDELETED(selected))))
		to_chat(user, span_adminnotice("That choice is no longer available."))
		return
	SSadmin_verbs.dynamic_invoke_verb(user, type, value)

/// The command that runs the verb: its name with dashes, as the verb panel sends it.
/datum/admin_verb/proc/command() as text
	return replacetext(replacetext(name, "\"", ""), " ", "-")

/// Assigns the verb to the admin.
/datum/admin_verb/proc/assign_to_client(client/admin) as null
	grant(admin, granted_verb(verb_path), src)

/// Unassigns the verb from the admin.
/datum/admin_verb/proc/unassign_from_client(client/admin) as null
	revoke(admin, granted_verb(verb_path), src)

/// Only registered one-argument verbs with an explicit map binding accept a picked target.
/datum/admin_verb/proc/target_kind() /*returns: path*/
	switch(type)
		if(/datum/admin_verb/take_picture, /datum/admin_verb/add_mob_for_narration, /datum/admin_verb/cmd_admin_delete, /datum/admin_verb/debug_variables, /datum/admin_verb/mark_datum, /datum/admin_verb/tag_datum)
			return /atom
		if(/datum/admin_verb/heat_show_links, /datum/admin_verb/e1_list_activations, /datum/admin_verb/dx_why_redrawn, /datum/admin_verb/e2_explain_type, /datum/admin_verb/e2_explain_interaction)
			return /atom
		if(/datum/admin_verb/machine_access_check)
			return /obj/machinery
		if(/datum/admin_verb/modify_event_collector)
			return /obj/structure/event_collector
		if(/datum/admin_verb/jumptoturf)
			return /turf
		if(/datum/admin_verb/atmos_toggle_debug)
			return /obj/machinery/atmospherics
		if(/datum/admin_verb/make_sound, /datum/admin_verb/possess)
			return /obj
		if(/datum/admin_verb/modify_robot)
			return /mob/living/silicon/robot
		if(/datum/admin_verb/cmd_admin_pm_context, /datum/admin_verb/jumptomob, /datum/admin_verb/show_player_panel, /datum/admin_verb/show_traitor_panel, /datum/admin_verb/cmd_admin_direct_narrate)
			return /mob
		if(/datum/admin_verb/cmd_admin_rejuvenate, /datum/admin_verb/Getmob, /datum/admin_verb/cmd_admin_check_contents, /datum/admin_verb/cmd_admin_check_player_logs, /datum/admin_verb/resize, /datum/admin_verb/admin_give_modifier, /datum/admin_verb/trace_injury_mitigation)
			return /mob/living
	return null

/datum/admin_verb/proc/target_picker() as num
	return !isnull(target_kind())

/// Inspect and native clicks resolve the same argument. Never target a HUD, nullspace or a container's contents.
/datum/admin_verb/proc/target_argument(atom/target) as /atom
	if(!istype(target) || QDELETED(target))
		return null
	// BYOND isobj() includes non-mob movables such as the HUD click catcher.
	if(!isturf(target) && (!(ismob(target) || istype(target, /obj)) || !isturf(target.loc)))
		return null
	var/kind = target_kind()
	if(kind == /turf)
		return get_turf(target)
	return kind && istype(target, kind) ? target : null

/datum/admin_verb/proc/target_picker_accepts(atom/target) as num
	return !!target_argument(target)

/client/proc/admin_target_allowed(datum/admin_verb/V) as num
	if(IsAdminAdvancedProcCall() || !istype(V) || !V.target_picker() || SSadmin_verbs.verb_by_id(V.id) != V)
		return FALSE
	var/datum/admins/H = admin_holder_of(src)
	return H && H.owner() == src && mob && mob.client == src && admin_require(src, V.permissions, "staff.target.[V.id]") && SSadmin_verbs.verify_visibility(src, V)

/client/proc/admin_cancel_target() as num
	var/datum/admins/H = admin_holder_of(src)
	if(!istype(H?.click_intercept, /datum/admin_verb))
		return FALSE
	rel_clear(H, nameof(H.click_intercept))
	rel_clear(H, nameof(H.target_actor))
	winset(src, SKIN_MAP, "right-click=false")
	return TRUE

/client/proc/admin_select_target(datum/admin_verb/V) as num
	if(!admin_target_allowed(V) || !istext(V.category))
		return FALSE
	var/datum/admins/H = admin_holder_of(src)
	if(H.click_intercept == V)
		admin_cancel_target()
		to_chat(src, span_adminnotice("[V.name] cancelled."))
		return TRUE
	if(H.click_intercept && !istype(H.click_intercept, /datum/admin_verb))
		to_chat(src, span_adminnotice("Finish the current placement first or press Escape."))
		return FALSE
	rel_set(H, nameof(H.click_intercept), V)
	rel_set(H, nameof(H.target_actor), mob)
	winset(src, SKIN_MAP, "right-click=true")
	var/pick_name = "a map target"
	switch(V.target_kind())
		if(/obj/machinery)
			pick_name = "a machine"
		if(/obj/structure/event_collector)
			pick_name = "an event collector"
		if(/obj)
			pick_name = "an object"
		if(/mob)
			pick_name = "a mob"
		if(/mob/living)
			pick_name = "a living mob"
		if(/mob/living/silicon/robot)
			pick_name = "a robot"
	to_chat(src, span_adminnotice("[V.name] — click [pick_name]. Right-click or press Escape to cancel."))
	return TRUE

/// Neither the panel nor the earlier click confers authority. Bind the current subject and check the current view at dispatch.
/client/proc/admin_apply_target(datum/admin_verb/V, atom/target) as num
	if(!admin_target_allowed(V))
		return FALSE
	var/atom/argument = V.target_argument(target)
	if(!argument || !(target in view(src.view, eye || mob)) || (V.type == /datum/admin_verb/add_mob_for_narration && !(target in exterior_orange(world.view, mob))) || (V.type == /datum/admin_verb/atmos_toggle_debug && !(target in view(world.view, mob))))
		to_chat(src, span_adminnotice("[V.name] needs a valid target in view."))
		return FALSE
	admin_cancel_target()
	log_admin("[key_name(src)] selected [target] ([target.type]) at [AREACOORD(target)] for [V.name].")
	SSadmin_verbs.dynamic_invoke_verb(src, V.type, argument)
	return TRUE

/mob/input_map_pick(atom/target, params as text)
	var/datum/admin_verb/V = client?.click_intercept()
	if(!istype(V))
		return FALSE
	return V.InterceptClickOn(src, params, target)

/datum/admin_verb/proc/InterceptClickOn(mob/user, params as text, atom/target) as num
	var/client/C = user?.client
	var/datum/admins/H = admin_holder_of(C)
	if(!H || H.click_intercept != src)
		return FALSE
	if(H.target_actor != user || input_click_right_plain(params))
		C.admin_cancel_target()
		to_chat(C, span_adminnotice("[name] cancelled."))
		return TRUE
	if(!input_click_plain(params))
		return TRUE
	if(istype(target, /atom/movable/screen/click_catcher))
		return FALSE // Its click_on() resolves the underlying turf and submits that click.
	C.admin_cancel_target()
	C.admin_apply_target(src, target)
	return TRUE
