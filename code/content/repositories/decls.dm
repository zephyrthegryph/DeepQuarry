// /datum/decl is a subtype used for singletons that should never have more than one instance
// in existence at a time. If you want to use a /datum/decl you should use a pattern like:
//     var/datum/decl/somedecl/mydecl = GET_DECL(/datum/decl/somedecl)

// /datum/decls are created the first time they are fetched from decls_repository and will
// hold their state in vars and need no setup call when created in this way.

// decls_repository.get_decls_of_type() and decls_repository.get_decls_of_subtype()
// can be used similarly to typesof() and subtypesof(), returning assoc instance lists.

// The /datum/decl commandments:
//     I.   Thou shalt not create a /datum/decl with new().
//     II.  Thou shalt not del() or qdel() a /datum/decl.
//     III. Thou shalt not write a decl that relies on arguments supplied to New().
//     IV.  Thou shalt not give a /datum/decl an Initialize(); a registry of decls is built by whatever reads it.

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/repository/decls)
/datum/repository/decls
	var/list/fetched_decls //: list(path = /datum/decl)
	var/list/fetched_decl_types //: list(path = list(path = /datum/decl|null))
	var/list/fetched_decl_subtypes //: list(path = list(path = /datum/decl|null))

/datum/repository/decls/New()
	..()
	fetched_decls = list()
	fetched_decl_types = list()
	fetched_decl_subtypes = list()

/// A memoized lookup: a decl is built once from its type and never replaced, so a read of one has nothing to subscribe to.
PROC_SUMMARY(/datum/repository/decls/proc/get_decl)
/datum/repository/decls/proc/get_decl(decl_type /*: path /datum/decl */) as /datum/decl
	ASSERT(ispath(decl_type))
	. = fetched_decls[decl_type]
	if(!.)
		. = new decl_type()
		fetched_decls[decl_type] = .

/datum/repository/decls/proc/get_decls(list/decl_types) as /list /*returns: list(path = /datum/decl|null)*/
	. = list()
	for(var/decl_type in decl_types)
		.[decl_type] = get_decl(decl_type)

/datum/repository/decls/proc/get_decls_unassociated(list/decl_types) as /list /*returns: list(/datum/decl|null)*/
	. = list()
	for(var/decl_type in decl_types)
		. += get_decl(decl_type)

/datum/repository/decls/proc/get_decls_of_type(decl_prototype /*: path */) as /list /*returns: list(path = /datum/decl|null)*/
	. = fetched_decl_types[decl_prototype]
	if(!.)
		. = get_decls(typesof(decl_prototype))
		fetched_decl_types[decl_prototype] = .

/// The same memoization over a prototype's subtypes.
PROC_SUMMARY(/datum/repository/decls/proc/get_decls_of_subtype)
/datum/repository/decls/proc/get_decls_of_subtype(decl_prototype /*: path */) as /list /*returns: list(path = /datum/decl|null)*/
	. = fetched_decl_subtypes[decl_prototype]
	if(!.)
		. = get_decls(subtypesof(decl_prototype))
		fetched_decl_subtypes[decl_prototype] = .

// Decls are immutable singletons and refuse deletion.
/datum/decl/lifecycle_keep(force as num)
	stack_trace("Prevented attempt to delete a decl instance: [log_info_line(src)]")
	return TRUE
