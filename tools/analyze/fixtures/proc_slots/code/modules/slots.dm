/proc/after(datum/owner, delay, handler, key = null, clock = 0, list/with = null)
	PROC_SLOT(handler)
	return call(owner, handler)(arglist(with))

/datum/probe/proc/fire()
	return 1

/datum/probe/proc/step_on(count, then_proc)
	PROC_SLOT(then_proc)
	return count

/datum/probe/proc/start()
	after(src, 1 SECONDS, PROC_REF(fire))
	after(src, 1 SECONDS, PROC_REF(step_on), with = list(1, PROC_REF(fire)))
	after(src, PROC_REF(fire), 1 SECONDS)

/datum/other/proc/step_on(count, then_proc)
	return count

/datum/other/proc/go(datum/other/O)
	O.step_on(1, 2)
	var/x = TYPE_PROC_REF(/datum/other, step_on)
	return x

/datum/base/New(handler)
	PROC_SLOT(handler)

/datum/base/sub/New(piece, lane)
	..(null)

/proc/make_sub()
	return new /datum/base/sub(1, 2)

/datum/probe/proc/start_tested()
	if(!after(src, 1 SECONDS, PROC_REF(step_on), with = list(1, PROC_REF(fire))))
		return 0
	return 1

/datum/multiline/New(count,
	handler
)
	PROC_SLOT(handler)

/proc/make_multiline()
	return new /datum/multiline(1, 2)
