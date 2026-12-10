// The content half of the act context (code/host/acts/context.dm): the field that names /obj/item.

/// The item the actor holds (an op's held item; null on a world action that has none): requirements read it in any context.
/datum/act/action/var/obj/item/held
/// The atom dragged onto the target (a drag op's, gesture(GESTURE_DRAG): a mob, a machine or an item; null on any other op).
/datum/act/action/var/atom/movable/dragged
