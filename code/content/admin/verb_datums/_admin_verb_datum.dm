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
	VAR_PROTECTED/verb_path //! The path to the verb proc.

// Admin verbs are singletons.
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/admin_verb)

/// These verbs open their own picker when launched without command-line arguments.
/datum/admin_verb/proc/button_picker()
	return istype(src, /datum/admin_verb/Jump) || istype(src, /datum/admin_verb/jumptocoord) || istype(src, /datum/admin_verb/spawn_atom)

/// The command that runs the verb: its name with dashes, as the verb panel sends it.
/datum/admin_verb/proc/command()
	return replacetext(replacetext(name, "\"", ""), " ", "-")

/// Assigns the verb to the admin.
/datum/admin_verb/proc/assign_to_client(client/admin)
	grant(admin, granted_verb(verb_path), src)

/// Unassigns the verb from the admin.
/datum/admin_verb/proc/unassign_from_client(client/admin)
	revoke(admin, granted_verb(verb_path), src)

/// Only registered one-argument verbs with an explicit map binding accept a picked target.
/datum/admin_verb/proc/target_kind()
	switch(type)
		if(/datum/admin_verb/cmd_admin_delete, /datum/admin_verb/debug_variables)
			return /atom
		if(/datum/admin_verb/jumptoturf)
			return /turf
		if(/datum/admin_verb/jumptomob, /datum/admin_verb/show_player_panel)
			return /mob
		if(/datum/admin_verb/Getmob, /datum/admin_verb/cmd_admin_check_contents)
			return /mob/living
	return null

/datum/admin_verb/proc/target_picker()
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

/datum/admin_verb/proc/target_picker_accepts(atom/target)
	return !!target_argument(target)

/client/proc/admin_target_allowed(datum/admin_verb/V)
	if(IsAdminAdvancedProcCall() || !istype(V) || !V.target_picker() || SSadmin_verbs.verb_by_id(V.id) != V)
		return FALSE
	var/datum/admins/H = admin_holder_of(src)
	return H && H.owner() == src && mob && mob.client == src && admin_require(src, V.permissions, "staff.target.[V.id]") && SSadmin_verbs.verify_visibility(src, V)

/client/proc/admin_cancel_target()
	var/datum/admins/H = admin_holder_of(src)
	if(!istype(H?.click_intercept, /datum/admin_verb))
		return FALSE
	rel_clear(H, nameof(H.click_intercept))
	rel_clear(H, nameof(H.target_actor))
	winset(src, SKIN_MAP, "right-click=false")
	return TRUE

/client/proc/admin_select_target(datum/admin_verb/V)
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
	var/pick_name = ispath(V.target_kind(), /mob) ? "a mob" : "a map target"
	to_chat(src, span_adminnotice("[V.name] — click [pick_name]. Right-click or press Escape to cancel."))
	return TRUE

/// Neither the panel nor the earlier click confers authority. Bind the current subject and check the current view at dispatch.
/client/proc/admin_apply_target(datum/admin_verb/V, atom/target)
	if(!admin_target_allowed(V))
		return FALSE
	var/atom/argument = V.target_argument(target)
	if(!argument || !(target in view(src.view, eye || mob)))
		to_chat(src, span_adminnotice("[V.name] needs a valid target in view."))
		return FALSE
	admin_cancel_target()
	log_admin("[key_name(src)] selected [target] ([target.type]) at [AREACOORD(target)] for [V.name].")
	SSadmin_verbs.dynamic_invoke_verb(src, V.type, argument)
	return TRUE

/mob/input_map_pick(atom/target, params)
	var/datum/admin_verb/V = client?.click_intercept()
	if(!istype(V))
		return FALSE
	return V.InterceptClickOn(src, params, target)

/datum/admin_verb/proc/InterceptClickOn(mob/user, params, atom/target)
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
