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

/// `drag`: the provider is the atom a drag op's gesture(GESTURE_DRAG) brought (op_plan_drags()), not an item in the actor's hand.
/datum/act/action/proc/set_held_provider(atom/movable/provider, drag = FALSE)
	return

/// Does plan P answer only a drag (gesture(GESTURE_DRAG))? Its held-side atom is then the dragged one.
/proc/op_plan_drags(datum/op_plan/P)
	return LAZYACCESS(P?.selects, "gesture") == GESTURE_DRAG
