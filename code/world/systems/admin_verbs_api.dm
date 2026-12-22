// The admin verb system's API (code/world/systems/admin_verbs.dm declares the system).
//
//   SSadmin_verbs.browser_verbs_for(client)       the verbs the Admin Verbs browser lists for this admin
//   SSadmin_verbs.verb_by_id(id)                  the admin verb with this ADMIN_VERB path name
//   SSadmin_verbs.is_admin_verb_name(name)        whether a verb panel entry of this name is an ADMIN_VERB
//   SSadmin_verbs.visibility_flags_of(client)     the visibility flags (Localhost, Map-Debug) the admin has on
//   SSadmin_verbs.browser_resolve(id, rights, flags) / browser_run(client, id)   resolve and run a verb from the browser

/// Called when setup begins or rolls back. Both surfaces cache the available verbs.
/datum/system/admin_verbs/proc/refresh_round_verbs() as null
	for(var/client/C in GLOB.clients)
		var/datum/admins/holder = admin_holder_of(C)
		if(holder)
			C.init_verbs()
			holder.verb_browser?.update_static_data_for_all_viewers()

/// Only expose verbs that can act on this specific Inspect subject.
/datum/system/admin_verbs/proc/inspect_verbs_for(client/admin, atom/subject) as /list /*returns: list(list(text = text))*/
	var/list/rows /*: list(list(text = text)) */ = list()
	if(!admin_holder_of(admin))
		return rows
	var/rights = admin_rank_flags(admin)
	var/list/flags = visibility_flags_of(admin)
	for(var/verb_type in admin_verbs_by_type)
		var/datum/admin_verb/V = admin_verbs_by_type[verb_type]
		if(V.target_picker() && verb_open_to(V, rights, flags) && V.target_picker_accepts(subject))
			rows += list(list("id" = V.id, "name" = V.name))
	return rows

/datum/system/admin_verbs/proc/browser_verbs_for(client/admin) as /list /*returns: list(/datum/admin_verb)*/
	return browser_verbs(admin_rank_flags(admin), visibility_flags_of(admin))

/datum/system/admin_verbs/proc/verb_by_id(id as text) as /datum/admin_verb
	return admin_verbs_by_id[id]

/datum/system/admin_verbs/proc/is_admin_verb_name(verb_name as text) as num
	return !!admin_verb_names[verb_name]

/datum/system/admin_verbs/proc/visibility_flags_of(client/admin) as num
	return admin_visibility_flags[admin?.ckey]
