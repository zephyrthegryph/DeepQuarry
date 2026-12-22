/datum/stack
	var/list/items = list() /* ALLOW(instance_list): d: stack datum contents */ //: list(json|/datum)
/datum/stack/proc/Push(value /*: json|/datum */) as null
	items.Add(value)

/datum/stack/proc/Pop() /*returns: json|/datum*/
	if(!items.len) return null
	. = items[items.len]
	items.len--

/datum/stack/proc/Top() /*returns: json|/datum*/ //returns the item on the top of the stack without removing it
	if(!items.len) return null
	return items[items.len]

/datum/stack/proc/Copy() as /datum/stack
	var/datum/stack/S=new()
	S.items=src.items.Copy()
	return S

/datum/stack/proc/Clear() as null
	items.Cut()
