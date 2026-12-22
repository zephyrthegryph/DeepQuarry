/datum/operation_compatibility/item_specificity(type)
	if(!ispath(type, /obj/item))
		return 0
	if(type == /obj/item)
		return 1
	return length(splittext("[type]", "/"))

/datum/operation_compatibility/broad_item_type(type)
	return type == /obj/item

/obj/item/op_is_item()
	return TRUE

CAPABILITIES(/datum/act/action)
	ref_one(nameof(held))
	ref_one(nameof(dragged))

/datum/act/action/held_provider()
	return held || dragged

/datum/act/action/set_held_provider(atom/movable/provider, drag = FALSE as num)
	rel_set(src, nameof(held), drag ? null : provider)
	rel_set(src, nameof(dragged), drag ? provider : null)

/// A released context must not keep a borrowed relation alive when its pool resets the fields.
/datum/act/action/release()
	if(!isnull(held))
		rel_set(src, nameof(held), null)
	if(!isnull(dragged))
		rel_set(src, nameof(dragged), null)
	return ..()
