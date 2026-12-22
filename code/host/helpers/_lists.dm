/*
 * Holds procs to help with list operations
 * Contains groups:
 * Misc
 * Sorting
 */

/*
 * Misc
 */

/*
 * ## Lazylists
 *
 * * What is a lazylist?
 *
 * True to its name a lazylist is a lazy instantiated list.
 * It is a list that is only created when necessary (when it has elements) and is null when empty.
 *
 * * Why use a lazylist?
 *
 * Lazylists save memory - an empty list that is never used takes up more memory than just `null`.
 *
 * * When to use a lazylist?
 *
 * Lazylists are best used on hot types when making lists that are not always used.
 *
 * For example, if you were adding a list to all atoms that tracks the names of people who touched it,
 * you would want to use a lazylist because most atoms will never be touched by anyone.
 *
 * * How do I use a lazylist?
 *
 * A lazylist is just a list you defined as `null` rather than `list()`.
 * Then, you use the LAZY* macros to interact with it, which are essentially null-safe ways to interact with a list.
 *
 * Note that you probably should not be using these macros if your list is not a lazylist.
 * This will obfuscate the code and make it a bit harder to read and debug.
 *
 * Generally speaking you shouldn't be checking if your lazylist is `null` yourself, the macros will do that for you.
 * Remember that LAZYLEN (and by extension, length) will return 0 if the list is null.
 */

///Initialize the lazylist
#define LAZYINITLIST(L) do { if (!L) { L = list(); } } while(0)
///Returns the key of the submitted item in the list
#define LAZYFIND(L, V) (L ? L.Find(V) : 0)
///Returns a copy of the lazylist, or a new empty list if it is null
#define LAZYCOPY(L) (L ? L.Copy() : list())

/// Returns the top (last) element from the list, does not remove it from the list. Stack functionality.
/proc/peek(list/target_list /*: list(T) */) /*returns: element(target_list)*/
	var/list_length = length(target_list)
	if(list_length != 0)
		return target_list[list_length]

//Returns a list in plain english as a string
/proc/english_list(list/input /*: list(T) */, nothing_text = "nothing" as text, and_text = " and " as text, comma_text = ", " as text, final_comma_text = "," as text) as text
	// this proc cannot be merged with counting_english_list to maintain compatibility
	// with shoddy use of this proc for code logic and for cases that require original order
	switch(length(input))
		if(0) return nothing_text
		if(1) return "[input[1]]"
		if(2) return "[input[1]][and_text][input[2]]"
		else  return "[jointext(input, comma_text, 1, -1)][final_comma_text][and_text][input[input.len]]"

// Determiner constants
#define DET_NONE		0x00
#define DET_DEFINITE	0x01 // the
#define DET_INDEFINITE	0x02 // a, an, some
#define DET_AUTO		0x04

//Returns list element or null. Should prevent "index out of bounds" error.
/proc/listgetindex(list/list /*: list(T) */,index as num|text) /*returns: text|list(/datum)*/
	if(istype(list) && list.len)
		if(isnum(index))
			if(InRange(index,1,list.len))
				return list[index]
		else if(index in list)
			return list[index]
	return

//Return either pick(list) or null if list is not of type /list or is empty
/proc/safepick(list/list /*: list(T) */) /*returns: element(list)*/
	if(!islist(list) || !list.len)
		return
	return pick(list)

//Checks if the list is empty
/proc/isemptylist(list/list /*: list(T) */) as num
	if(!list.len)
		return 1
	return 0

//Checks for specific types in a list
/proc/is_type_in_list(atom/A, list/L /*: list(path) */) as num
	READS_FROM() // the type of a thing against a list of types: nothing that changes
	for(var/type in L)
		if(istype(A, type))
			return 1
	return 0

//Checks for specific paths in a list
/**
 * Arguments:
 * A : Typepath to check
 * L : A list of typepath to check A against
 * zebra: Wether to use the value of the path in the list instead of just returning TRUE when a match is found
 */
/proc/is_path_in_list(A /*: path */, list/L /*: list(path) */, zebra = FALSE as num) /*returns: num|path*/
	for(var/path in L)
		if(ispath(A, path))
			return !zebra || L[path]
	return 0

//////////////////////////////////////////////////////
// "typecache" utilities - Making and searching them
//////////////////////////////////////////////////////

//Checks for specific types in specifically structured (Assoc "type" = TRUE) lists ('typecaches')
/proc/is_type_in_typecache(datum/A /*: /datum|path */, list/L /*: list(path = num) */) as num
	if(!LAZYLEN(L) || !A)
		return FALSE
	return L[ispath(A) ? A : A.type]

//returns a new list with only atoms that are in typecache L
/proc/typecache_filter_list(list/atoms /*: list(/atom) */, list/typecache /*: list(path = num) */) as /list /*returns: list(/atom)*/
	. = list()
	for(var/atom/A as anything in atoms)
		if(typecache[A.type])
			. += A

/proc/typecache_filter_multi_list_exclusion(list/atoms /*: list(/atom) */, list/typecache_include /*: list(path = num) */, list/typecache_exclude /*: list(path = num) */) as /list /*returns: list(/atom)*/
	. = list()
	for(var/atom/A as anything in atoms)
		if(typecache_include[A.type] && !typecache_exclude[A.type])
			. += A

//Like typesof() or subtypesof(), but returns a typecache instead of a list
/proc/typecacheof(path /*: path|list(path) */, ignore_root_path as num, only_root_path = FALSE as num) as /list /*returns: list(path = num)*/
	if(ispath(path))
		var/list/types = list()
		if(only_root_path)
			types = list(path)
		else
			types = ignore_root_path ? subtypesof(path) : typesof(path)
		var/list/L = list()
		for(var/T in types)
			L[T] = TRUE
		return L
	else if(islist(path))
		var/list/pathlist = path
		var/list/L = list()
		if(ignore_root_path)
			for(var/P in pathlist)
				for(var/T in subtypesof(P))
					L[T] = TRUE
		else
			for(var/P in pathlist)
				if(only_root_path)
					L[P] = TRUE
				else
					for(var/T in typesof(P))
						L[T] = TRUE
		return L

//////////////////////////////////////////////////////

//Removes any null entries from the list
/proc/listclearnulls(list/list /*: list(T) */) as null
	if(istype(list))
		while(null in list)
			list -= null
	return

/*
 * Returns list containing all the entries from first list that are not present in second.
 * If skiprep = 1, repeated elements are treated as one.
 * If either of arguments is not a list, returns null
 */
/proc/difflist(list/first /*: list(T) */, list/second /*: list(T) */, skiprep=0 as num) as /list /*returns: list(T)*/
	if(!islist(first) || !islist(second))
		return
	var/list/result = list()
	if(skiprep)
		for(var/e in first)
			if(!(e in result) && !(e in second))
				result += e
	else
		result = first - second
	return result

/**
 * Removes any null entries from the list
 * Returns TRUE if the list had nulls, FALSE otherwise
**/
/proc/list_clear_nulls(list/list_to_clear /*: list(T) */) as num
	return (list_to_clear.RemoveAll(null) > 0)

/*
Two lists may be different (A!=B) even if they have the same elements.
This actually tests if they have the same entries and values.
*/
/proc/same_entries(list/first /*: list(T) */, list/second /*: list(T) */) as num
	if(!islist(first) || !islist(second))
		return 0
	if(length(first) != length(second))
		return 0
	for(var/entry in first)
		if(!(entry in second) || (first[entry] != second[entry]))
			return 0
	return 1

/*
Checks if a list has the same entries and values as an element of big.
*/
/proc/in_as_list(list/little /*: list(T) */, list/big /*: list(T) */) as num
	if(!islist(big))
		return 0
	for(var/element in big)
		if(same_entries(little, element))
			return 1
	return 0

/// Picks a key of an assoc list by weight. A null weight (a plain list entry) counts as 1; a weight of 0 or below is never picked. The list is
/// only read, never written. An empty list, or one whose weights are all 0 or below, returns null.
/proc/pickweight(list/L /*: list(T) */) /*returns: element(L)*/
	var/total = 0
	for(var/item in L)
		var/weight = L[item]
		if(isnull(weight))
			weight = 1
		if(isnum(weight) && weight > 0)
			total += weight
	if(total <= 0)
		return null

	var/roll = rand() * total
	var/last = null
	for(var/item in L)
		var/weight = L[item]
		if(isnull(weight))
			weight = 1
		if(!isnum(weight) || weight <= 0)
			continue
		last = item
		roll -= weight
		if(roll < 0)
			return item
	return last // float rounding at the top of the range

//Pick a random element from the list and remove it from the list.
/proc/pick_n_take(list/listfrom /*: list(T) */) /*returns: element(listfrom)*/
	if (listfrom.len > 0)
		var/picked = pick(listfrom)
		listfrom -= picked
		return picked
	return null

//Returns the top(last) element from the list and removes it from the list (typical stack function)
/proc/pop(list/listfrom /*: list(T) */) /*returns: element(listfrom)*/
	if (listfrom.len > 0)
		var/picked = listfrom[listfrom.len]
		listfrom.len--
		return picked
	return null

//Returns the next element in parameter list after first appearance of parameter element. If it is the last element of the list or not present in list, returns first element.
/proc/next_in_list(element /*: T */, list/L /*: list(T) */) /*returns: element(L)*/
	for(var/i = 1, i <= L.len, i++)
		if(L[i] == element)
			// Wrap around to the first element when element is in the last slot.
			return (i < L.len) ? L[i + 1] : L[1]
	return L[1]

/*
 * Sorting
 */

//Randomize: Return the list in a random order
/proc/shuffle(list/L /*: list(T) */) as /list /*returns: list(T)*/
	if(!L)
		return

	L = L.Copy()

	for(var/i=1; i<L.len; i++)
		L.Swap(i, rand(i,L.len))
	return L

//same, but returns nothing and acts on list in place
/proc/shuffle_inplace(list/L /*: list(T) */) as null
	if(!L)
		return

	for(var/i=1, i<L.len, ++i)
		L.Swap(i,rand(i,L.len))

//same, but returns nothing and acts on list in place (also handles associated values properly)
/proc/uniqueList_inplace(list/L /*: list(T) */) as null
	var/temp = L.Copy()
	L.len = 0
	for(var/key in temp)
		if (isnum(key))
			L |= key
		else
			L[key] = temp[key]

// Return a list of the values in an assoc list (including null)
/proc/list_values(list/L /*: list(/turf = /turf) */) as /list /*returns: list(/turf)*/
	var/list/V  = list()
	V.len = L.len // Preallocate!
	for(var/i in 1 to L.len)
		V[i] = L[L[i]]  // We avoid += in case the value is itself a list
	return V

//Mergesort: divides up the list into halves to begin the sort
/proc/sortKey(list/client/L, order = 1 as num) as /list /*returns: list(/client)*/
	if(isnull(L) || L.len < 2)
		return L
	var/middle = L.len / 2 + 1
	return mergeKey(sortKey(L.Copy(0,middle)), sortKey(L.Copy(middle)), order)

//Mergsort: does the actual sorting and returns the results back to sortAtom
/proc/mergeKey(list/client/L, list/client/R, order = 1 as num) as /list /*returns: list(/client)*/
	var/Li=1
	var/Ri=1
	var/list/result /*: list(/client) */ = new()
	while(Li <= L.len && Ri <= R.len)
		var/client/rL = L[Li]
		var/client/rR = R[Ri]
		if(sorttext(rL.ckey, rR.ckey) == order)
			result += L[Li++]
		else
			result += R[Ri++]

	if(Li <= L.len)
		return (result + L.Copy(Li, 0))
	return (result + R.Copy(Ri, 0))

//any value in a list
/proc/sortList(list/L /*: list(T) */, cmp /*: /proc */=/proc/cmp_text_asc) as /list /*returns: list(T)*/
	PROC_SLOT(cmp)
	return sortTim(L.Copy(), cmp)

//Mergsorge: uses sortList() but uses the var's name specifically. This should probably be using mergeAtom() instead
/proc/sortNames(list/L /*: list(/atom) */) as /list /*returns: list(text = /atom)*/
	var/list/Q /*: list(text = /atom) */ = new()
	for(var/atom/x in L)
		Q[x.name] = x
	return sortList(Q)

// List of lists, sorts by element[key] - for things like crew monitoring computer sorting records by name.
/proc/sortByKey(list/L /*: list(list(text = json|/datum)) */, key as text) as /list /*returns: list(list(text = json|/datum))*/
	if(L.len < 2)
		return L
	var/middle = L.len / 2 + 1
	return mergeKeyedLists(sortByKey(L.Copy(0, middle), key), sortByKey(L.Copy(middle), key), key)

/proc/mergeKeyedLists(list/L /*: list(list(text = json|/datum)) */, list/R /*: list(list(text = json|/datum)) */, key as text) as /list /*returns: list(list(text = json|/datum))*/
	var/Li=1
	var/Ri=1
	var/list/result /*: list(list(text = json|/datum)|text) */ = new()
	while(Li <= L.len && Ri <= R.len)
		if(sorttext(L[Li][key], R[Ri][key]) < 1)
			// Works around list += list2 merging lists; it's not pretty but it works
			result += "temp item"
			result[result.len] = R[Ri++]
		else
			result += "temp item"
			result[result.len] = L[Li++]

	if(Li <= L.len)
		return (result + L.Copy(Li, 0))
	return (result + R.Copy(Ri, 0))

//Mergesort: any value in a list, preserves key=value structure
/proc/sortAssoc(list/L /*: list(T) */) as /list /*returns: list(T)*/
	if(L.len < 2)
		return L
	var/middle = L.len / 2 + 1 // Copy is first,second-1
	return mergeAssoc(sortAssoc(L.Copy(0,middle)), sortAssoc(L.Copy(middle))) //second parameter null = to end of list

/proc/mergeAssoc(list/L /*: list(T) */, list/R /*: list(T) */) as /list /*returns: list(T)*/
	var/Li=1
	var/Ri=1
	var/list/result = new()
	while(Li <= L.len && Ri <= R.len)
		if(sorttext(L[Li], R[Ri]) < 1)
			result += R&R[Ri++]
		else
			result += L&L[Li++]

	if(Li <= L.len)
		return (result + L.Copy(Li, 0))
	return (result + R.Copy(Ri, 0))

// Macros to test for bits in a bitfield. Note, that this is for use with indexes, not bit-masks!
#define BITTEST(bitfield,index)  ((bitfield)  &   (1 << (index)))
#define BITSET(bitfield,index)   (bitfield)  |=  (1 << (index))
#define BITRESET(bitfield,index) (bitfield)  &= ~(1 << (index))
#define BITFLIP(bitfield,index)  (bitfield)  ^=  (1 << (index))

// Returns the key based on the index
/proc/get_key_by_index(list/L /*: list(T) */, index as num) /*returns: element(L)*/
	var/i = 1
	for(var/key in L)
		if(index == i)
			return key
		i++
	return null

// Returns the key based on the index
/proc/get_key_by_value(list/L /*: list(T) */, value) /*returns: element(L)*/
	for(var/key in L)
		if(L[key] == value)
			return key

//Don't use this on lists larger than half a dozen or so
/proc/dd_sortedObjectList(list/L /*: list(/datum) */, cache /*: list(/datum = num|text) */=list()) as /list /*returns: list(/datum)*/
	if(L.len < 2)
		return L
	var/middle = L.len / 2 + 1 // Copy is first,second-1
	return dd_mergeObjectList(dd_sortedObjectList(L.Copy(0,middle), cache), dd_sortedObjectList(L.Copy(middle), cache), cache) //second parameter null = to end of list

/proc/dd_mergeObjectList(list/L /*: list(/datum) */, list/R /*: list(/datum) */, list/cache /*: list(/datum = num|text) */) as /list /*returns: list(/datum)*/
	var/Li=1
	var/Ri=1
	var/list/result /*: list(/datum) */ = new()
	while(Li <= L.len && Ri <= R.len)
		var/LLi = L[Li]
		var/RRi = R[Ri]
		var/LLiV = cache[LLi]
		var/RRiV = cache[RRi]
		if(!LLiV)
			LLiV = LLi:dd_SortValue()
			cache[LLi] = LLiV
		if(!RRiV)
			RRiV = RRi:dd_SortValue()
			cache[RRi] = RRiV
		if(LLiV < RRiV)
			result += L[Li++]
		else
			result += R[Ri++]

	if(Li <= L.len)
		return (result + L.Copy(Li, 0))
	return (result + R.Copy(Ri, 0))

// Insert an object into a sorted list, preserving sortedness
/proc/dd_insertObjectList(list/L /*: list(/datum) */, O /*: /datum */) as null
	var/min = 1
	var/max = L.len
	var/Oval = O:dd_SortValue()

	while(1)
		var/mid = min+round((max-min)/2)

		if(mid == max)
			L.Insert(mid, O)
			return

		var/Lmid = L[mid]
		var/midval = Lmid:dd_SortValue()
		if(Oval == midval)
			L.Insert(mid, O)
			return
		else if(Oval < midval)
			max = mid
		else
			min = mid+1

/*
/proc/dd_sortedObjectList(list/incoming) as /list /*returns: list(/datum)*/
	/*
	   Use binary search to order by dd_SortValue().
	   This works by going to the half-point of the list, seeing if the node in
	   question is higher or lower cost, then going halfway up or down the list
	   and checking again. This is a very fast way to sort an item into a list.
	*/
	var/list/sorted_list = new()
	var/low_index
	var/high_index
	var/insert_index
	var/midway_calc
	var/current_index
	var/current_item
	var/current_item_value
	var/current_sort_object_value
	var/list/list_bottom

	var/current_sort_object
	for (current_sort_object in incoming)
		low_index = 1
		high_index = sorted_list.len
		while (low_index <= high_index)
			// Figure out the midpoint, rounding up for fractions.  (BYOND rounds down, so add 1 if necessary.)
			midway_calc = (low_index + high_index) / 2
			current_index = round(midway_calc)
			if (midway_calc > current_index)
				current_index++
			current_item = sorted_list[current_index]

			current_item_value = current_item:dd_SortValue()
			current_sort_object_value = current_sort_object:dd_SortValue()
			if (current_sort_object_value < current_item_value)
				high_index = current_index - 1
			else if (current_sort_object_value > current_item_value)
				low_index = current_index + 1
			else
				// current_sort_object == current_item
				low_index = current_index
				break

		// Insert before low_index.
		insert_index = low_index

		// Special case adding to end of list.
		if (insert_index > sorted_list.len)
			sorted_list += current_sort_object
			continue

		// Because BYOND lists don't support insert, have to do it by:
		// 1) taking out bottom of list, 2) adding item, 3) putting back bottom of list.
		list_bottom = sorted_list.Copy(insert_index)
		sorted_list.Cut(insert_index)
		sorted_list += current_sort_object
		sorted_list += list_bottom
	return sorted_list
*/

/proc/dd_sortedtextlist(list/incoming /*: list(text) */, case_sensitive = 0 as num) as /list /*returns: list(text)*/
	// Returns a new list with the text values sorted.
	// Use binary search to order by sortValue.
	// This works by going to the half-point of the list, seeing if the node in question is higher or lower cost,
	// then going halfway up or down the list and checking again.
	// This is a very fast way to sort an item into a list.
	var/list/sorted_text = new()
	var/low_index
	var/high_index
	var/insert_index
	var/midway_calc
	var/current_index
	var/current_item
	var/list/list_bottom
	var/sort_result

	var/current_sort_text
	for (current_sort_text in incoming)
		low_index = 1
		high_index = sorted_text.len
		while (low_index <= high_index)
			// Figure out the midpoint, rounding up for fractions.  (BYOND rounds down, so add 1 if necessary.)
			midway_calc = (low_index + high_index) / 2
			current_index = round(midway_calc)
			if (midway_calc > current_index)
				current_index++
			current_item = sorted_text[current_index]

			if (case_sensitive)
				sort_result = sorttextEx(current_sort_text, current_item)
			else
				sort_result = sorttext(current_sort_text, current_item)

			switch(sort_result)
				if (1)
					high_index = current_index - 1	// current_sort_text < current_item
				if (-1)
					low_index = current_index + 1	// current_sort_text > current_item
				if (0)
					low_index = current_index		// current_sort_text == current_item
					break

		// Insert before low_index.
		insert_index = low_index

		// Special case adding to end of list.
		if (insert_index > sorted_text.len)
			sorted_text += current_sort_text
			continue

		// Because BYOND lists don't support insert, have to do it by:
		// 1) taking out bottom of list, 2) adding item, 3) putting back bottom of list.
		list_bottom = sorted_text.Copy(insert_index)
		sorted_text.Cut(insert_index)
		sorted_text += current_sort_text
		sorted_text += list_bottom
	return sorted_text

/datum/proc/dd_SortValue() as num|text
	return "[src]"

/proc/subtypesof(prototype /*: /datum|path */) as /list /*returns: list(path)*/
	return (typesof(prototype) - prototype)

//creates every subtype of prototype (excluding prototype) and adds it to list L.
//if no list/L is provided, one is created.
/proc/init_subtypes(prototype /*: path */, list/L /*: list(/datum) */) as /list /*returns: list(/datum)*/
	if(!istype(L))	L = list()
	for(var/path in subtypesof(prototype))
		L += new path()
	return L

//creates every subtype of prototype (excluding prototype) and adds it to list L as a type/instance pair.
//if no list/L is provided, one is created.
//Move a single element from position fromIndex within a list, to position toIndex
//All elements in the range [1,toIndex) before the move will be before the pivot afterwards
//All elements in the range [toIndex, L.len+1) before the move will be after the pivot afterwards
//In other words, it's as if the range [fromIndex,toIndex) have been rotated using a <<< operation common to other languages.
//fromIndex and toIndex must be in the range [1,L.len+1]
//This will preserve associations ~Carnie
/proc/moveElement(list/L /*: list(T) */, fromIndex as num, toIndex as num) as null
	if(fromIndex == toIndex || fromIndex+1 == toIndex)	//no need to move
		return
	if(fromIndex > toIndex)
		++fromIndex	//since a null will be inserted before fromIndex, the index needs to be nudged right by one

	L.Insert(toIndex, null)
	L.Swap(fromIndex, toIndex)
	L.Cut(fromIndex, fromIndex+1)

//Move elements [fromIndex,fromIndex+len) to [toIndex-len, toIndex)
//Same as moveElement but for ranges of elements
//This will preserve associations ~Carnie
/proc/moveRange(list/L /*: list(T) */, fromIndex as num, toIndex as num, len=1 as num) as null
	var/distance = abs(toIndex - fromIndex)
	if(len >= distance)	//there are more elements to be moved than the distance to be moved. Therefore the same result can be achieved (with fewer operations) by moving elements between where we are and where we are going. The result being, our range we are moving is shifted left or right by dist elements
		if(fromIndex <= toIndex)
			return	//no need to move
		fromIndex += len	//we want to shift left instead of right

		for(var/i=0, i<distance, ++i)
			L.Insert(fromIndex, null)
			L.Swap(fromIndex, toIndex)
			L.Cut(toIndex, toIndex+1)
	else
		if(fromIndex > toIndex)
			fromIndex += len

		for(var/i=0, i<len, ++i)
			L.Insert(toIndex, null)
			L.Swap(fromIndex, toIndex)
			L.Cut(fromIndex, fromIndex+1)

//replaces reverseList ~Carnie
/proc/reverse_range(list/inserted_list /*: list(T) */, start = 1 as num, end = 0 as num) as /list /*returns: list(T)*/
	if(inserted_list.len)
		start = start % inserted_list.len
		end = end % (inserted_list.len + 1)
		if(start <= 0)
			start += inserted_list.len
		if(end <= 0)
			end += inserted_list.len + 1

		--end
		while(start < end)
			inserted_list.Swap(start++, end--)

	return inserted_list

//Copies a list, and all lists inside it recusively
//Does not copy any other reference type
/proc/deepCopyList(list/l /*: list(T) */) as /list /*returns: list(T)*/
	if(!islist(l))
		return l
	. = l.Copy()
	for(var/i = 1 to l.len)
		if(islist(.[i]))
			.[i] = .(.[i])

//Return a list with no duplicate entries
/proc/uniqueList(list/L /*: list(T) */) as /list /*returns: list(T)*/
	. = list()
	for(var/i in L)
		. |= i

#define listequal(A, B) (A.len == B.len && !length(A^B))

/proc/popleft(list/L /*: list(T) */) /*returns: element(L)*/
	if(L.len)
		. = L[1]
		L.Cut(1,2)

//generates a list used to randomize transit animations so they aren't in lockstep
/proc/get_cross_shift_list(size as num) as /list /*returns: list(num)*/
	var/list/result = list()

	result += rand(0, 14)
	for(var/i in 2 to size)
		var/list/shifts = list(0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14)
		shifts -= result[i - 1] //consecutive shifts should not be equal
		if(i == size)
			shifts -= result[1] //because shift list is a ring buffer
		result += pick(shifts)

	return result

DECLARE_SHARED_CACHE_EX(json_decoded, GLOBAL_PROC_REF(build_json_decoded), SC_NEVER, 1024, 0) //: list(text = json)

/proc/build_json_decoded(json_to_decode /*: json */) /*returns: json*/
	return json_decode(json_to_decode)

//takes an input_key, as text, and the list of keys already used, outputting a replacement key in the format of "[input_key] ([number_of_duplicates])" if it finds a duplicate
//use this for lists of things that might have the same name, like mobs or objects, that you plan on giving to a player as input
/proc/avoid_assoc_duplicate_keys(input_key as text, list/used_key_list /*: list(text = num) */) as text
	if(!input_key || !istype(used_key_list))
		return
	if(used_key_list[input_key])
		used_key_list[input_key]++
		input_key = "[input_key] ([used_key_list[input_key]])"
	else
		used_key_list[input_key] = 1
	return input_key

// Generic listoflist safe add and removal macros:
///If value is a list, wrap it in a list so it can be used with list add/remove operations
#define LIST_VALUE_WRAP_LISTS(value) (islist(value) ? list(value) : value)
///Add an untyped item to a list, taking care to handle list items by wrapping them in a list to remove the footgun
#define UNTYPED_LIST_ADD(list, item) (list += LIST_VALUE_WRAP_LISTS(item))
///Remove an untyped item to a list, taking care to handle list items by wrapping them in a list to remove the footgun
#define UNTYPED_LIST_REMOVE(list, item) (list -= LIST_VALUE_WRAP_LISTS(item))

/// Passed into BINARY_INSERT to compare keys
#define COMPARE_KEY __BIN_LIST[__BIN_MID]
/// Passed into BINARY_INSERT to compare values
#define COMPARE_VALUE __BIN_LIST[__BIN_LIST[__BIN_MID]]

/****
	* Binary search sorted insert
	* INPUT: Object to be inserted
	* LIST: List to insert object into
	* TYPECONT: The typepath of the contents of the list
	* COMPARE: The object to compare against, usualy the same as INPUT
	* COMPARISON: The variable on the objects to compare
	* COMPTYPE: How should the values be compared? Either COMPARE_KEY or COMPARE_VALUE.
	*/
#define BINARY_INSERT(INPUT, LIST, TYPECONT, COMPARE, COMPARISON, COMPTYPE) \
	do {\
		var/list/__BIN_LIST = LIST;\
		var/__BIN_CTTL = length(__BIN_LIST);\
		if(!__BIN_CTTL) {\
			__BIN_LIST += INPUT;\
		} else {\
			var/__BIN_LEFT = 1;\
			var/__BIN_RIGHT = __BIN_CTTL;\
			var/__BIN_MID = (__BIN_LEFT + __BIN_RIGHT) >> 1;\
			var ##TYPECONT/__BIN_ITEM;\
			while(__BIN_LEFT < __BIN_RIGHT) {\
				__BIN_ITEM = COMPTYPE;\
				if(__BIN_ITEM.##COMPARISON <= COMPARE.##COMPARISON) {\
					__BIN_LEFT = __BIN_MID + 1;\
				} else {\
					__BIN_RIGHT = __BIN_MID;\
				};\
				__BIN_MID = (__BIN_LEFT + __BIN_RIGHT) >> 1;\
			};\
			__BIN_ITEM = COMPTYPE;\
			__BIN_MID = __BIN_ITEM.##COMPARISON > COMPARE.##COMPARISON ? __BIN_MID : __BIN_MID + 1;\
			__BIN_LIST.Insert(__BIN_MID, INPUT);\
		};\
	} while(FALSE)

/// A version of deep_copy_list that actually supports associative list nesting: list(list(list("a" = "b"))) will actually copy correctly.
/proc/deep_copy_list_alt(list/inserted_list /*: list(T) */) as /list /*returns: list(T)*/
	if(!islist(inserted_list))
		return inserted_list
	var/copied_list = inserted_list.Copy()
	. = copied_list
	for(var/key_or_value in inserted_list)
		if(isnum_safe(key_or_value) || !inserted_list[key_or_value])
			continue
		var/value = inserted_list[key_or_value]
		var/new_value = value
		if(islist(value))
			new_value = deep_copy_list_alt(value)
		copied_list[key_or_value] = new_value

/// Turns an associative list into a flat list of keys
/proc/assoc_to_keys(list/input /*: list(T) */) as /list /*returns: list(T)*/
	var/list/keys = list()
	for(var/key in input)
		UNTYPED_LIST_ADD(keys, key)
	return keys

///compare two lists, returns TRUE if they are the same
/proc/compare_list(list/l /*: list(T) */,list/d /*: list(T) */) as num
	if(!islist(l) || !islist(d))
		return FALSE

	if(l.len != d.len)
		return FALSE

	for(var/i in 1 to l.len)
		if(l[i] != d[i])
			return FALSE

	return TRUE

//TG sort_list
///uses sort_list() but uses the var's name specifically. This should probably be using mergeAtom() instead
/proc/sort_names(list/list_to_sort /*: list(T) */, order=1 as num) as /list /*returns: list(T)*/
	return sortTim(list_to_sort.Copy(), order >= 0 ? GLOBAL_PROC_REF(cmp_name_asc) : GLOBAL_PROC_REF(cmp_name_dsc))

/// Compares 2 lists, returns TRUE if they are the same
/proc/deep_compare_list(list/list_1 /*: list(T) */, list/list_2 /*: list(T) */) as num
	if(list_1 == list_2)
		return TRUE

	if(!islist(list_1) || !islist(list_2))
		return FALSE

	if(list_1.len != list_2.len)
		return FALSE

	for(var/i in 1 to list_1.len)
		var/key_1 = list_1[i]
		var/key_2 = list_2[i]
		if (islist(key_1) && islist(key_2))
			if(!deep_compare_list(key_1, key_2))
				return FALSE
		else if(key_1 != key_2)
			return FALSE
		if(istext(key_1) || islist(key_1) || ispath(key_1) || isdatum(key_1) || key_1 == world)
			var/value_1 = list_1[key_1]
			var/value_2 = list_2[key_1]
			if (islist(value_1) && islist(value_2))
				if(!deep_compare_list(value_1, value_2))
					return FALSE
			else if(value_1 != value_2)
				return FALSE
	return TRUE

/**
 * Attempts to convert a numeric keyed alist of (2=second, 1=first) to a list of (first, second).
 *
 * If you instead want to discard values and keep only keys, just do list + alist.
 *
 * Arguments:
 * * to_flatten - The alist with sequential numeric keys to extract values from into a normal list.
 * * assert - Whether to assert every key is numeric and in bounds.
 */
/proc/flatten_numeric_alist(alist/to_flatten /*: alist(num = num) */, assert=TRUE as num) as /list /*returns: list(num)*/

	var/count = length(to_flatten)
	if(assert)
		for(var/key in to_flatten)
			if(!isnum(key) || key < 1 || key > count)
				CRASH("flatten_numeric_alist not possible for alist: [json_encode(to_flatten)]")

	var/list/retval /*: list(num) */ = list()
	for(var/i in 1 to count)
		retval += to_flatten[i]
	return retval

/proc/pick_weight(list/list_to_pick /*: list(T) */) /*returns: element(list_to_pick)*/
	var/total = 0
	var/item
	for(item in list_to_pick)
		if(!list_to_pick[item])
			list_to_pick[item] = 0
		total += list_to_pick[item]

	total = rand(1, total)
	for(item in list_to_pick)
		total -= list_to_pick[item]
		if(total <= 0 && list_to_pick[item])
			return item

	return null

/proc/bitfield_to_list(bitfield = 0 as num, list/wordlist /*: list(text) */) as /list /*returns: list(num|text)*/
	var/list/return_list /*: list(num|text) */ = list()
	if(islist(wordlist))
		var/max = min(wordlist.len, 24)
		var/bit = 1
		for(var/i in 1 to max)
			if(bitfield & bit)
				return_list += wordlist[i]
			bit = bit << 1
	else
		for(var/bit_number = 0 to 23)
			var/bit = 1 << bit_number
			if(bitfield & bit)
				return_list += bit

	return return_list

/// TRUE when every element of L is null or a `type`: the by-name boundary's test before it stores a copy of L into a `var/list/T`
/// (tools/analyze/src/gens/var_setters.rs), so a typed list's elements hold their type without a check anywhere else. An association's
/// value is not an element and is not tested.
/proc/list_elements_are(list/L /*: list(T) */, type /*: path */) as num
	READS_FROM() // reads the list it is given, nothing that changes
	for(var/x in L)
		if(!isnull(x) && !istype(x, type))
			return FALSE
	return TRUE
