/atom/proc/type_verbs() as /list /*returns: list(/proc|/datum/type_verb)*/
	SHOULD_CALL_PARENT(TRUE)
	return list()

// type_verbs() entries with flags (doc/rewrite/lifecycle.md "Starting state").
//
//	/mob/living/simple_mob/vore/wolf/type_verbs()
//		. = ..()
//		. += type_verb(/mob/living/proc/set_size, login = TRUE)
//
// A plain path in type_verbs() is on every instance from init. type_verb(path, login = TRUE) puts it on a mob only
// once a player has had it (applied at Login by verb_store_login(); an NPC-only mob never carries it): the old
// DECLARE_LOGIN_VERB, which is now a thin wrapper over this entry. The composed list is split once per type
// (type_verbs_always() / type_verbs_login()); nothing is stored per instance.

/// A type_verbs() entry carrying flags. Never written after construction; made fresh by each type_verb() call and dropped once its type's list is split
/// (type_verbs_split_build() reads the verb path and the flag, so nothing needs two entries of the same verb to be one object).
/datum/type_verb
	var/verb_path //: /proc|null
	/// Only on a mob, and only once a player has had it (Login).
	var/login = FALSE as num

/// A type_verbs() entry: the verb path itself, or with login = TRUE an entry the verb store applies at Login.
/proc/type_verb(verb_path /*: /proc */, login = FALSE as num) /*returns: /proc|/datum/type_verb*/
	if(!login)
		return verb_path
	var/datum/type_verb/entry = new
	entry.verb_path = verb_path
	entry.login = TRUE
	return entry

/// type -> list(always paths, login paths): the split of the type's composed type_verbs().
GLOBAL_LIST_EMPTY(type_verbs_split) //: list(path = tuple(list(/proc), list(/proc)))

/// The verb paths every instance of A's type has from init (type_verbs() without its login entries). Shared.
/proc/type_verbs_always(atom/A) as /list /*returns: list(/proc)*/
	var/list/split /*: tuple(list(/proc), list(/proc)) */ = GLOB.type_verbs_split[A.type] || type_verbs_split_build(A)
	return split[1]

/// The verb paths a mob of A's type has once a player has had it (type_verb(..., login = TRUE)). Shared.
/proc/type_verbs_login(atom/A) as /list /*returns: list(/proc)*/
	var/list/split /*: tuple(list(/proc), list(/proc)) */ = GLOB.type_verbs_split[A.type] || type_verbs_split_build(A)
	return split[2]

/proc/type_verbs_split_build(atom/A) as /list /*returns: tuple(list(/proc), list(/proc))*/
	var/list/always = list()
	var/list/login = list()
	for(var/entry in type_list(A, TYPE_PROC_REF(/atom, type_verbs)))
		if(istype(entry, /datum/type_verb))
			var/datum/type_verb/flagged = entry
			if(!ismob(A))
				stack_trace("type_verb([flagged.verb_path], login = TRUE) on [A.type]: only mobs log in; dropped")
				continue
			login |= flagged.verb_path
			always -= flagged.verb_path
		else if(!(entry in login))
			always |= entry
	var/list/split = list(always, login)
	GLOB.type_verbs_split[A.type] = split
	return split
