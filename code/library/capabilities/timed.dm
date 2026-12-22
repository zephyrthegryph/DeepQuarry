// Timed state (doc/rewrite/dx_conventions.md §7).
//
//	timed_set(src, nameof(emp_disabled), TRUE, for_time = 90 SECONDS / severity)
//	time_left(src, nameof(emp_disabled))
//
// timed_set() writes the var through its registered setter (TRACKED or SETTER; a var with none is refused),
// and when for_time runs out writes the var's value from before the call back
// the same way, so every reader (draw, should_run, UI) reacts on its own: there is no lapse hook.
// CLOCK_OWN runs on the holder's own clock (paused in stasis or suspension) in a keyed after() that the
// holder's teardown cancels; CLOCK_WORLD runs on real time. Setting again replaces the timer;
// keep_longer = TRUE keeps whichever of the two ends later.

/// var name -> list(token, prior value, clock).
/datum/var/tmp/list/timed_until //: list(text = tuple(num, num|null, num, num|null))

/// Identifies one timed_set() so a replaced timer that still fires is ignored.
GLOBAL_VAR_INIT(timed_token_seq, 0) //: num|null

#define TIMED_TOKEN 1
#define TIMED_PRIOR 2
#define TIMED_CLOCK 3
/// The value timed_set wrote: the revert only fires while the var still holds it (M5).
#define TIMED_SET_VALUE 4

/// Writes V on D through its registered setter. Framework use only.
/proc/timed_write(datum/D, var_name as text, value) as null
	// Only a registered setter (TRACKED / SETTER): a proc merely named set_<x> may take other args.
	if(hascall(D, "__setter_[var_name]"))
		call(D, "set_[var_name]")(value)
		return
	CRASH("timed_set: [D.type].[var_name] has no registered setter (TRACKED or SETTER): a timed state is a tracked var")

/proc/timed_set(datum/D, var_name as text, value as num, for_time as num, clock = CLOCK_WORLD as num, keep_longer = FALSE as num, revert_to) as num
	if(isnull(for_time))
		CRASH("timed_set: for_time is required ([D?.type].[var_name]); write through the setter for a permanent change")
	if(for_time <= 0)
		return FALSE // a zero or negative duration changes nothing (never a permanent write)
	if(!D || QDELING(D) || !(var_name in D.vars))
		CRASH("timed_set: [D?.type] has no var [var_name]")
	var/list/pending = D.timed_until?[var_name]
	if(keep_longer && pending && time_left(D, var_name) > for_time)
		return FALSE
	var/prior = pending ? pending[TIMED_PRIOR] : D.get_var_by_name(var_name)
	if(!isnull(revert_to))
		prior = revert_to
	if(pending)
		timed_cancel(D, var_name)
	timed_write(D, var_name, value)
	if(!for_time)
		return TRUE
	var/token = ++GLOB.timed_token_seq
	LAZYSET(D.timed_until, var_name, list(token, prior, clock, D.get_var_by_name(var_name)))
	if(clock == CLOCK_WORLD)
		// Real time runs on the global owner. It holds a ref text, not D, so the timer never keeps a
		// deleted holder alive; the token check drops a stale or reused ref.
		after(null, for_time, GLOBAL_PROC_REF(timed_expire_ref), key = "timed:[SHARED_CACHE_UID(D)]:[var_name]", with = list(REF(D), var_name, token))
	else
		after(D, for_time, GLOBAL_PROC_REF(timed_expire), key = "timed:[var_name]", with = list(D, var_name, token))
	return TRUE

/proc/timed_expire_ref(ref_text, var_name as text, token) as null
	var/datum/D = locate(ref_text)
	if(isdatum(D))
		timed_expire(D, var_name, token)

/proc/timed_expire(datum/D, var_name as text, token) as null
	if(QDELETED(D))
		return
	var/list/pending = D.timed_until?[var_name]
	if(!pending || pending[TIMED_TOKEN] != token)
		return
	LAZYREMOVE(D.timed_until, var_name)
	// M5: something else wrote the var since (through its setter, the only other writer): keep it.
	if(D.get_var_by_name(var_name) != pending[TIMED_SET_VALUE])
		return
	timed_write(D, var_name, pending[TIMED_PRIOR])

/// Steps `steps` times in `direction`, one step every `delay` deciseconds (the old sleep()/step() drift loop), on
/// this atom's clock; deleting it drops the rest.
/atom/movable/proc/drift(direction as num, steps as num, delay as num) as null
	if(steps > 0)
		after(src, delay, PROC_REF(drift_step), with = list(direction, steps, delay))

/atom/movable/proc/drift_step(direction as num, steps, delay as num) as null
	step(src, direction)
	drift(direction, steps - 1, delay)

/// Deciseconds until var_name reverts (0 when nothing is pending), on the clock it was set on.
/proc/time_left(datum/D, var_name as text) as num
	var/list/pending = D.timed_until?[var_name]
	if(!pending)
		return 0
	if(pending[TIMED_CLOCK] == CLOCK_WORLD)
		return after_left(null, "timed:[SHARED_CACHE_UID(D)]:[var_name]")
	return after_left(D, "timed:[var_name]")

/// Cancels a pending revert, leaving the current value.
/proc/timed_cancel(datum/D, var_name as text) as null
	var/list/pending = D.timed_until?[var_name]
	if(!pending)
		return
	LAZYREMOVE(D.timed_until, var_name)
	if(pending[TIMED_CLOCK] == CLOCK_WORLD)
		cancel_after(null, "timed:[SHARED_CACHE_UID(D)]:[var_name]")
	else
		cancel_after(D, "timed:[var_name]")

#undef TIMED_TOKEN
#undef TIMED_PRIOR
#undef TIMED_CLOCK
#undef TIMED_SET_VALUE

/// Cancels every pending timed revert of D (its teardown: world-clock slots live on the global owner).
/proc/timed_cancel_all(datum/D) as null
	for(var/var_name in D.timed_until)
		timed_cancel(D, var_name)
	D.timed_until = null

/// Knocks the thing about: `steps` random steps, a few deciseconds apart.
/atom/movable/proc/scatter_steps(steps as num) as null
	var/delay = 0
	for(var/i in 1 to steps)
		after(src, delay, PROC_REF(scatter_step))
		delay += rand(2, 4)

/atom/movable/proc/scatter_step() as null
	step(src, pick(GLOB.cardinal))

/// Turns through `dirs` in order, `interval` deciseconds apart (a wiggle or a dance).
/atom/proc/dir_sequence(list/dirs /*: list(num) */, interval = 1 as num) as null
	var/delay = 0
	for(var/d in dirs)
		after(src, delay, TYPE_PROC_REF(/atom, set_dir), with = list(d))
		delay += interval

/// Cycles the atom's colour through `colors`, `interval` deciseconds apart (a warning flash).
/atom/proc/color_sequence(list/colors /*: list(text) */, interval = 1 as num) as null
	var/delay = 0
	for(var/c in colors)
		after(src, delay, TYPE_PROC_REF(/atom, set_base_color), with = list(c))
		delay += interval
