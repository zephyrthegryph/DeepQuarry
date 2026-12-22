// observer_events moved to /atom/var/observer_event_listeners (code/datums/sparse_vars/observer_events.dm).
// Component is sparse: only atoms that actually register listeners pay.
// `register`/`unregister` are /atom/procs (they existed before our refactor,
// keeping them as instance methods doesn't add proc-table cost). The internal
// list lookup goes through the global helper get_listener_list_from_event.

/atom/on_destroy(force as num)
	// Peek (no component allocation). If nothing ever registered an
	// observer-event on this atom, there's no component, no listeners,
	// and we skip the whole iteration — important for transient boot-time
	// atoms (seed library, prototype objects) that are spawned and qdel'd
	// without ever participating in the observer-events system.
	var/list/destroy_listeners = peek_listener_list_from_event(src, OBSERVER_EVENT_DESTROY)
	if(destroy_listeners)
		for(var/destroy_listener in destroy_listeners)
			call_named(destroy_listener, destroy_listeners[destroy_listener], src)
	// Component qdels with the atom; no manual cleanup needed.
	..()
	// alternate appearances (code/modules/entopics/alternate_appearance.dm) leave everyone who saw them.
	remove_all_alt_appearances()

/atom/proc/register(event as text, procOwner /*: /obj/item/card/id/syndicate */, proc_call /*: /proc */) as null
	var/list/listeners = get_listener_list_from_event(src, event)
	listeners[procOwner] = proc_call

/atom/proc/unregister(event as text, procOwner) as null
	var/list/listeners = get_listener_list_from_event(src, event)
	listeners -= procOwner
