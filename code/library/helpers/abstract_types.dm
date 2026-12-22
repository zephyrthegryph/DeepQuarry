/// Returns a list of all abstract typepaths for all datums
GLOBAL_TABLE(get_abstract_types, GLOBAL_PROC_REF(build_get_abstract_types)) //: list(text = list(path = num))

/proc/build_get_abstract_types() as /list /*returns: list(path = num)*/
	var/list/abstracts
	abstracts = list()
	for(var/datum/sometype /*: path /datum */ as anything in subtypesof(/datum))
		if(sometype == sometype::abstract_type)
			abstracts[sometype::abstract_type] = TRUE

	return abstracts

// The time complexity of these two procs is really bad, sitting at O(n * m).
// And yet, the overhead is ridiculously small for some reason. We never figured out why.
// So doing list subtraction instead of filtering is faster in all cases, at least for now.
// If we ever breach like 3000-5000 abstract types, that will likely change.
// As of right now we're at 272 or so, with subtraction being ~10x faster.
// Curse this language, for you shall live in hell alongside me.

/// Like subtypesof, but automatically excludes abstract typepaths
/proc/valid_subtypesof(datum/sometype) as /list /*returns: list(path)*/
	return subtypesof(sometype) - GLOBAL_TABLE_GET(get_abstract_types)

/// Returns a list of concrete types under abstract sub-branches of `root`
/proc/get_abstract_branch_descendants(datum/root) as /list /*returns: list(path)*/
	var/list/abstracts /*: list(path = num) */ = GLOBAL_TABLE_GET(get_abstract_types)
	var/list/to_remove /*: list(path) */ = list()
	var/list/seen_abstract_parents /*: list(path = num) */ = list()

	for (var/datum/sometype /*: path /datum */ as anything in subtypesof(root))
		if (abstracts[sometype])
			continue

		var/datum/parenttype /*: path /datum */ = sometype.parent_type
		while (parenttype && parenttype != root)
			if (seen_abstract_parents[parenttype] || (abstracts[parenttype]))
				seen_abstract_parents[parenttype] = TRUE
				to_remove += sometype
				break
			parenttype = parenttype.parent_type

	return to_remove
