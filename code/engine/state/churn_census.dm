// What keeps an idle server busy: counts of the repeated small things whose cost is spread too thinly over
// many procs for a profile to name the source. Framework points count into GLOB.churn_census (each count is
// one assoc increment), and the churn metrics source reports the busiest keys of each kind every sample:
//  - draw: entities refreshed by the refresh drain (their look, verbs and windows), by type
//  - timer: timers fired, by owner type and proc
//  - signal: radio signals posted, by frequency and sender type
//  - light: light sources updated by the lighting queue, by source atom type
//  - power_edit: cable network topology edits (power_topology_edited()), by what made them

GLOBAL_DATUM_INIT(churn_census, /datum/churn_census, new)

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/churn_census)
/// A singleton (GLOB.churn_census). Count with CHURN_COUNT() (__defines/metrics.dm).
/datum/churn_census
	/// key -> count since the churn source last took them (take()). Never null, so a count is one increment.
	var/list/draws //: list(path = num)
	var/list/timers //: list(text = num)
	var/list/signals //: list(text = num)
	var/list/lights //: list(path = num)
	var/list/power_edits //: list(path = num)

/datum/churn_census/New()
	. = ..()
	take()

/// The counts of every kind in the current window, without ending it (the MC Health panel reads them while the churn source owns the window).
/// The lists are the live ones: read them, never write them.
/datum/churn_census/proc/peek() as /list /*returns: list(text = list(path = num)|list(text = num))*/
	return list("draw" = draws, "timer" = timers, "signal" = signals, "light" = lights, "power_edit" = power_edits)

/// The counts of every kind since the last call, as list(kind = list(key = count)); starts the next window.
/datum/churn_census/proc/take() as /list /*returns: list(text = list(path = num)|list(text = num))*/
	. = list("draw" = draws, "timer" = timers, "signal" = signals, "light" = lights, "power_edit" = power_edits)
	draws = list()
	timers = list()
	signals = list()
	lights = list()
	power_edits = list()
