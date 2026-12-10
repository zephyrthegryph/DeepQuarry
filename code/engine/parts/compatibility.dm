GLOBAL_DATUM(operation_compatibility, /datum/operation_compatibility)

LIFECYCLE_KEEP_UNLESS_FORCED(/datum/operation_compatibility)
/// Library hooks the engine's op resolution asks (item ranking); input ordering remains owned by the operation engine.
/datum/operation_compatibility
/proc/operation_compatibility()
	RETURN_TYPE(/datum/operation_compatibility)
	if(!GLOB.operation_compatibility)
		GLOB.operation_compatibility = new /datum/operation_compatibility
	return GLOB.operation_compatibility

/datum/proc/op_timer_message(msg)
	return

/// The library defines which declared types are inventory items and how their bindings rank.
/datum/operation_compatibility/proc/item_specificity(type)
	return 0

/datum/operation_compatibility/proc/broad_item_type(type)
	return FALSE

/obj/proc/op_is_item()
	return FALSE

/proc/op_item_like(datum/held)
	var/obj/object = held
	return istype(object) && object.op_is_item()


/// The inventory adapter supplies the transient held-side provider carried by an action context: the held item, or on a drag op the
/// dragged atom (a mob, a machine or an item).
/datum/act/action/proc/held_provider()
	RETURN_TYPE(/atom/movable)
	return null

/// `drag`: the provider is a dragged atom (op_provider_dragged()), not an item in the actor's hand.
/datum/act/action/proc/set_held_provider(atom/movable/provider, drag = FALSE)
	return

/// Is `provider`, the held-side atom of an act of plan P, a dragged one (the act's dragged field) rather than the item in the actor's hand
/// (held)? On a drag op (gesture(GESTURE_DRAG)) it is, whatever it is; and an atom that is no item is never in a hand, so whatever brought it
/// (a drag answered by an op that does not pin one, a menu read for it), it was dragged.
/proc/op_provider_dragged(datum/op_plan/P, atom/movable/provider)
	return LAZYACCESS(P?.selects, "gesture") == GESTURE_DRAG || (provider && !op_item_like(provider))
