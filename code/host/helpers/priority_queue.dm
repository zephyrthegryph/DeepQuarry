//* This file is explicitly licensed under the MIT license. *//
//* Copyright (c) 2023 Citadel Station developers.          *//

/**
 * An array-backed priority queue.
 *
 * The "front" of the queue is popped first; check comparators.dm for what this means.
 */
/datum/priority_queue
	/// comparison function: a proc-ref slot field, set only from New()'s slot (the proc_slots lint), so no guard
	var/comparison
	/// internal array
	var/list/array

/datum/priority_queue/New(cmp)
	PROC_SLOT(cmp)
	comparison = cmp
	array = list()

/datum/priority_queue/proc/is_empty()
	return length(array) == 0

/datum/priority_queue/proc/enqueue(entry)
	// Indexed append, not +=: an entry may itself be a list (a search node).
	LAZYINITLIST(array)
	array.len++
	array[length(array)] = entry
	bubble_up(length(array))

/datum/priority_queue/proc/dequeue()
	if(length(array) == 0)
		return null
	. = LAZYACCESS(array, 1)
	LAZYINITLIST(array); array.Swap(1, length(array))
	array.Cut(length(array))
	bubble_down(1)

/datum/priority_queue/proc/peek()
	return length(array)? LAZYACCESS(array, 1) : null

// todo: define this
/datum/priority_queue/proc/bubble_up(index)
	while(index >= 2 && PLANNED_CALL_GLOBAL(comparison)(LAZYACCESS(array, index), LAZYACCESS(array, index / 2)) < 0)
		LAZYINITLIST(array); array.Swap(index, index / 2)
		index /= 2

// todo: define this
/datum/priority_queue/proc/bubble_down(index)
	var/length = length(array)
	var/next = index * 2
	while(next <= length)
		// left always exists, right doesn't necessarily exist
		if(PLANNED_CALL_GLOBAL(comparison)(LAZYACCESS(array, next), LAZYACCESS(array, index)) < 0)
			if(next < length && PLANNED_CALL_GLOBAL(comparison)(LAZYACCESS(array, next), LAZYACCESS(array, next + 1)) > 0)
				LAZYINITLIST(array); array.Swap(index, next + 1)
				index = next + 1
			else
				LAZYINITLIST(array); array.Swap(index, next)
				index = next
		else if(next < length && PLANNED_CALL_GLOBAL(comparison)(LAZYACCESS(array, next + 1), LAZYACCESS(array, index)) < 0)
			LAZYINITLIST(array); array.Swap(index, next + 1)
			index = next + 1
		else
			break
		next = index * 2

/**
 * returns copy of list of entries in no particular order
 */
/datum/priority_queue/proc/flattened()
	return LAZYCOPY(array)

/datum/priority_queue/proc/remove_index(index)
	var/length = length(array)
	if(!index || index > length)
		return
	if(index == length)
		. = LAZYACCESS(array, index)
		array.Cut(length(array))
		return
	. = LAZYACCESS(array, index)
	LAZYINITLIST(array); array.Swap(index, length)
	array.Cut(length(array))
	bubble_down(index)

/datum/priority_queue/proc/find(entry)
	return LAZYFIND(array, entry)

/datum/priority_queue/proc/remove_entry(entry)
	return remove_index(LAZYFIND(array, entry))

/datum/priority_queue/proc/size()
	return length(array)
