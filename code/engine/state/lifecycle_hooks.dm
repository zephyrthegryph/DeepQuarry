/datum/proc/lifecycle_keep(force as num) as num
	SHOULD_NOT_SLEEP(TRUE)
	// A registered singleton (REGISTRY_TYPE, doc/rewrite/ownership.md sec 2) is immortal: an
	// unforced qdel() of one is refused. Controllers keep the MC's own replacement rules.
	return !force && lifecycle_registry_immortal()


/datum/proc/lifecycle_dematerialize() as null
	return


/datum/proc/lifecycle_registry_immortal() as num
	return is_registered(src)

/datum/proc/on_destroy(force as num) as null
	SHOULD_CALL_PARENT(TRUE)
	return


/datum/proc/lifecycle_unbind() as null
	return

// The world's one early-init record (code/defines/engine/_init.dm, built before this file's macros exist) is never deleted.
LIFECYCLE_KEEP_UNLESS_FORCED(/datum/super_early_init)
