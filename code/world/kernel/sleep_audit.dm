// The missed-wake audit for things that sleep on their own timers or watches (was the sleeper behaviours).
//
// Something that parks itself between timers (a camera tracking a target, a belly with occupants, a status display, a
// dormant looping sound, a hibernating AI brain, a proximity-gated object) joins the audit with sleep_audit_join(src) and
// overrides sleep_violation(): null while its sleep holds, else why it should be awake. The kernel samples members on its
// audit step (code/world/systems/behaviours.dm); a violation is a log line on servers and a failure in tests.
// Members are held by handle (handle_of()), never strongly: a deleted member drops out at its next sample.

/// handle_of(member) -> TRUE, for every datum that joined the audit.
GLOBAL_ALIST_EMPTY(sleep_audited) //: alist(num|text = num)

/// `D` sleeps on its own timers or watches: the audit samples it from now on.
/proc/sleep_audit_join(datum/D) as null
	if(D && !QDELETED(D))
		GLOB.sleep_audited[handle_of(D)] = TRUE

/// For the audit: null while this datum's sleep holds, else why it should be awake.
/datum/proc/sleep_violation() as text
	SHOULD_NOT_SLEEP(TRUE)
	return null

/// Samples audit members and asks each whether it sleeps through work. Returns the findings; with `report`, a test failure
/// in unit tests and a log line on servers.
/proc/sleep_audit(sample = 64 as num, report = FALSE as num) as /list /*returns: list(text)*/
	var/list/findings /*: list(text) */ = list()
	var/alist/pool = GLOB.sleep_audited
	var/count = length(pool)
	if(!count)
		return findings
	var/list/members = list()
	for(var/member in pool)
		members += member
	var/list/keys = list()
	if(count <= sample)
		keys = members
	else
		for(var/i in 1 to sample)
			keys += members[rand(1, count)]
	for(var/key in keys)
		var/datum/D = handle_get(key)
		if(!D || QDELETED(D))
			pool -= key
			continue
		var/violation = D.sleep_violation()
		if(!violation)
			continue
		findings += "[D.type]: [violation]"
		if(!report)
			continue
		var/message = "SLEEP_AUDIT: MISSED WAKE [D] ([D.type]) sleeping: [violation]"
		log_runtime(message)
#if defined(UNIT_TESTS)
		if(GLOB.current_test)
			GLOB.current_test.Fail(message, __FILE__, __LINE__)
#endif
	return findings
