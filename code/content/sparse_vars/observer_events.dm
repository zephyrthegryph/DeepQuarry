// Per-atom observer-event listener lists: one lazy tmp assoc list on /atom
// (observer event -> list of listeners), a lazy state field.
// Global helpers (not /atom methods) to avoid bloating proc-tables of every /atom subtype.
//
// An atom whose list exists refuses serialization (/atom/state_refusal()).


/proc/get_listener_list_from_event(atom/a, observer_event as text) as /list /*returns: list(/datum = /proc)*/
	if(!a || QDELING(a))
		return list()
	var/list/by_event = STATE_PEEK(a, atom_misc, observer_listeners)
	if(!by_event)
		by_event = list()
		STATE_SET(a, atom_misc, observer_listeners, by_event)
	var/list/listeners = by_event[observer_event]
	if(!listeners)
		listeners = list()
		by_event[observer_event] = listeners
	return listeners

/// Read-only variant for hot paths that must not allocate storage when none
/// exists yet (e.g. /atom/Destroy()). Returns null when nothing is stored.
/proc/peek_listener_list_from_event(atom/a, observer_event as text) as /list /*returns: list(/datum = /proc)*/
	var/list/by_event = STATE_PEEK(a, atom_misc, observer_listeners)
	return by_event?[observer_event]
