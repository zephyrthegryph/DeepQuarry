// The 'meta' object contains information about its assigned 'action' object, like what departments it will affect.
// It is directly held inside the Game Master Event System.

// The code for actually executing an event should go inside the event object instead.
/datum/event2/meta
	// Name used for organization, shown in the debug verb for the GM system.
	// If null, the meta event will be discarded when the GM system initializes, so it is safe to use nameless subtypes for inheritence.
	var/name = null as text|null

	// If FALSE, the GM system won't pick this.
	// Some events set this to FALSE after running, to avoid running twice.
	var/enabled = TRUE as num

	// What departments the event attached might affect.
	var/list/departments //: list(text)

	// A guess on how disruptive to a round the event might be. If the action is chosen, the GM's
	// 'danger' score is increased by this number.
	// Negative numbers could be used to signify helpful events.
	var/chaos = 0 as num

	// A threshold the GM will use alongside its 'danger' score, to determine if it should pass
	// over the event associated with this object. The decision is based on
	var/chaotic_threshold = null as num|null

	// If true, the event won't have it's `enabled` var set to FALSE when ran by the GM system.
	var/reusable = FALSE as num

	// A string used to identify a 'class' of similar events.
	// If the event is not reusable, than all events sharing the same class are disabled.
	// Useful if you only ever want one event per round while having a lot of different subtypes of the event.
	var/event_class = null as text|null

	// Counter for how many times this event has been picked by the GM.
	// Can be used to make event repeats discouraged but not forbidden by adjusting the weight based on it.
	var/times_ran = 0 as num

	// The type path to the event associated with this meta object.
	// When the GM chooses this event, a new instance is made.
	// Seperate instances allow for multiple concurrent events without sharing state, e.g. two blobs.
	var/event_type = null //: path|null


// Called by the GM system to actually start an event.
/datum/event2/meta/proc/make_event() as /datum/event2/event
	var/datum/event2/event/E = new event_type()
	E.execute()
	return E

// Returns a TRUE or FALSE for if the GM system should be able to pick this event.
// Can be extended to check for more than just `enabled` later.
/datum/event2/meta/proc/can_pick() as num
	return enabled

/*
 * Procs to Override
 */

// Returns a number that determines how likely it is for the event to be picked over others.
// Individual events should override this for their own weights.
/datum/event2/meta/proc/get_weight() as num
	return 0


CAPABILITIES(/datum/event2/meta)
	per_type(nameof(departments), PROC_REF(build_departments), copy_on_write = TRUE)
	op("force", topic("force"), needs(req_rights(R_ADMIN|R_EVENT|R_DEBUG)), then(PROC_REF(topic_force)))
	op("toggle", topic("toggle"), needs(req_rights(R_ADMIN|R_EVENT|R_DEBUG)), then(PROC_REF(topic_toggle)))

/datum/event2/meta/proc/topic_force(datum/act/op/A) as num
	var/mob/user = A.actor
	// SSevent_ticker.start_event(event_type) // We don't use SSgame_master yet.
	message_admins("Event '[name]' was forced by [user.key].")
	return TRUE

/datum/event2/meta/proc/topic_toggle(datum/act/op/A) as num
	var/mob/user = A.actor
	enabled = !enabled
	message_admins("Event '[name]' was toggled [enabled ? "on" : "off"] by [user.key].")
	return TRUE

/datum/event2/meta/proc/build_departments() as /list /*returns: list(text)*/
	return list(DEPARTMENT_EVERYONE)
