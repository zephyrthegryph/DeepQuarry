// The explain tools of the declaration engine (doc/rewrite/final_api.html, section 15 "Tooling and enforcement"; section 19 "E1, declarations").
// They read the compiled tables and the live activations, never the declarations again, so what they print is what the engine runs, with the
// file:line of each entry kept in every build.

/// The merged compiled table of `type`, each item tagged with its origin (file:line): one line per capability and entry, a when() block's
/// entries indented, an entry a capability brought named for it. A fresh text.
/proc/explain_type(type /*: path */) as text
	var/datum/type_table/T = table_of_type(type)
	if(!T)
		return null
	return table_dump(T)

/// Reads compiled metadata only. Never calls activation_data or evaluates a formula.
/proc/explain_capability_plan(datum/holder) as text
	var/datum/type_table/T = table_of(holder)
	var/datum/own_table/O = own_table_of(holder)
	var/datum/derived_table/D = derived_table_of(holder)
	var/list/lines /*: list(null|text) */ = list("Lifecycle mask [T.hook_flags], revision [holder.rx?.capability_generation || 0]", explain_activations(holder))
	for(var/name in O.entries)
		var/list/row = O.entries[name]
		lines += "[name] [own_kind_name(row[OWNE_KIND])] policy [length(row) >= OWNE_ARG ? row[OWNE_ARG] : null] reverse [length(row) >= OWNE_PARTNER ? row[OWNE_PARTNER] : null] on delete [length(row) >= OWNE_OTHER_DELETED ? row[OWNE_OTHER_DELETED] : null]"
		var/mode = GLOB.rel_write_shadow ? "shadow" : (!GLOB.rel_write_specialize || GLOB.own_field_memo_off) ? "disabled" : "enabled"
		switch(O.write_paths?[name])
			if(OWNK_REL)
				lines += "  [mode] plain insert, type guard, reverse or derived link, live readers and grants. Ordinary on clear or replacement."
			if(OWNK_OWN)
				lines += "  [mode] scalar ownership, stamp, disposal and live readers. Ordinary for a movable on an atom."
			else
				lines += "  Ordinary write, [row[OWNE_LIST] ? "collection" : row[OWNE_PARTNER] ? "partner" : "policy or unresolved declaration"]."
	for(var/datum/derived_var/V as anything in D?.derived_vars)
		lines += "[V.name] reads [jointext(V.local_reads || list(), ", ")]"
	for(var/name in D?.by_var)
		lines += "[name] invalidates mask [D.by_var[name]]"
	for(var/link in D?.uses_by_link)
		for(var/datum/derived_use/U as anything in D.uses_by_link[link])
			lines += "[link].[U.remote] invalidates mask [U.mask]"
	return jointext(lines, "\n")
