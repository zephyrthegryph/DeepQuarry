// Script -> BYOND code procs
#define SCRIPT_MAX_REPLACEMENTS_ALLOWED 200
// --- List operations (lists known as vectors in n_script) ---

// Clone of list()
/proc/n_list() as /list /*returns: nested(text|num|/datum|null)*/
	var/list/returnlist = list()
	for(var/e in args)
		returnlist.Add(e)
	return returnlist

// Clone of pick()
/proc/n_pick() /*returns: json|/datum*/
	var/list/finalpick = list()
	for(var/e in args)
		if(isobject(e))
			if(istype(e, /list))
				var/list/sublist = e
				for(var/sube in sublist)
					finalpick.Add(sube)
				continue
		finalpick.Add(e)

	return pick(finalpick)

// Clone of list[]
/proc/n_listpos(list/L /*: list(json|/datum) */, pos /*: num */, value /*: json|/datum */) /*returns: json|/datum*/
	if(!istype(L, /list)) return
	if(isnum(pos))
		if(!value)
			if(L.len >= pos)
				return L[pos]
		else
			if(L.len >= pos)
				L[pos] = value
	else if(istext(pos))
		if(!value)
			return L[pos]
		else
			L[pos] = value

// Clone of list.Copy()
/proc/n_listcopy(list/L /*: list(json|/datum) */, start /*: num */, end /*: num */) as /list /*returns: list(/datum|json)*/
	if(!istype(L, /list)) return
	return L.Copy(start, end)

// Clone of list.Add()
/proc/n_listadd() as null
	var/list/chosenlist
	var/i = 1
	for(var/e in args)
		if(i == 1)
			if(isobject(e))
				if(istype(e, /list))
					chosenlist = e
			i = 2
		else
			if(chosenlist)
				chosenlist.Add(e)

// Clone of list.Remove()
/proc/n_listremove() as null
	var/list/chosenlist
	var/i = 1
	for(var/e in args)
		if(i == 1)
			if(isobject(e))
				if(istype(e, /list))
					chosenlist = e
			i = 2
		else
			if(chosenlist)
				chosenlist.Remove(e)

// Clone of list.Cut()
/proc/n_listcut(list/L /*: list(json|/datum) */, start /*: num */, end /*: num */) as num
	if(!istype(L, /list)) return
	return L.Cut(start, end)

// Clone of list.Swap()
/proc/n_listswap(list/L /*: list(json|/datum) */, firstindex /*: num */, secondindex /*: num */) as num
	if(!istype(L, /list)) return
	if(L.len >= secondindex && L.len >= firstindex)
		return L.Swap(firstindex, secondindex)

// Clone of list.Insert()
/proc/n_listinsert(list/L /*: list(json|/datum) */, index /*: num */, element /*: json|/datum */) as num
	if(!istype(L, /list)) return
	return L.Insert(index, element)

// --- Miscellaneous functions ---

// Clone of prob()
/proc/prob_chance(chance /*: num */) as num
	return prob(chance)

// Merge of list.Find() and findtext()
/proc/smartfind(haystack /*: text|list(json|/datum) */, needle /*: json|/datum */, start = 1 as num, end = 0 as num) as num
	if(haystack && needle)
		if(isobject(haystack))
			if(istype(haystack, /list))
				if(length(haystack) >= end && start > 0)
					var/list/listhaystack = haystack
					return listhaystack.Find(needle, start, end)

		else
			if(istext(haystack))
				if(length(haystack) >= end && start > 0)
					return findtext(haystack, needle, start, end)

// Clone of copytext()
/proc/docopytext(string as text, start = 1 as num, end = 0 as num) as text
	if(istext(string) && isnum(start) && isnum(end))
		if(start > 0)
			return copytext(string, start, end)

// Clone of length()
/proc/smartlength(container /*: text|list(json|/datum) */) as num
	if(container)
		if(istype(container, /list) || istext(container))
			return length(container)

// BY DONKIE~
// String stuff
/proc/n_lower(string as text) as text
	if(istext(string))
		return lowertext(string)

/proc/n_upper(string as text) as text
	if(istext(string))
		return uppertext(string)

/proc/string_explode(string as text, separator /*: text */) as /list /*returns: list(text)*/
	if(istext(string) && istext(separator))
		return splittext(string, separator)

/proc/n_repeat(string /*: text */, amount as num) as text
	if(istext(string) && isnum(amount))
		var/i
		var/newstring = ""
		if(length(newstring)*amount >=1000)
			return
		for(i=0, i<=amount, i++)
			if(i>=1000)
				break
			newstring = newstring + string

		return newstring

/proc/n_reverse(string as text) as text
	if(istext(string))
		var/newstring = ""
		var/i
		for(i=length(string), i>0, i--)
			if(i>=1000)
				break
			newstring = newstring + copytext(string, i, i+1)

		return newstring

// I don't know if it's neccesary to make my own proc, but I think I have to to be able to check for istext.
/proc/n_str2num(string /*: text */) as num
	if(istext(string))
		return text2num(string)

// Number shit
/proc/n_num2str(num /*: num */) as text
	if(isnum(num))
		return num2text(num)

// Squareroot
/proc/n_sqrt(num /*: num */) as num
	if(isnum(num))
		return sqrt(num)

// Magnitude of num
/proc/n_abs(num /*: num */) as num
	if(isnum(num))
		return abs(num)

// Round down
/proc/n_floor(num /*: num */) as num
	if(isnum(num))
		return round(num)

// Round up
/proc/n_ceil(num as num) as num
	if(isnum(num))
		return round(num) < num ? round(num) + 1 : round(num)

// Round to nearest integer
/proc/n_round(num /*: num */) as num
	if(isnum(num))
		if(num-round(num)<0.5)
			return round(num)
		return n_ceil(num)

// Clamps N between min and max
/proc/n_clamp(num /*: num */, min /*: num */=-1, max=1 as num) as num
	if(isnum(num)&&isnum(min)&&isnum(max))
		if(num<=min)
			return min
		if(num>=max)
			return max
		return num

// Returns 1 if N is inbetween Min and Max
/proc/n_inrange(num as num, min=-1 as num, max=1 as num) as num
	if(isnum(num)&&isnum(min)&&isnum(max))
		return ((min <= num) && (num <= max))
// END OF BY DONKIE :(

// Non-recursive
// Imported from Mono string.ReplaceUnchecked
/proc/string_replacetext(haystack as text,a /*: text */,b /*: text */) as text
	if(istext(haystack)&&istext(a)&&istext(b))
		var/i = 1
		var/lenh=length(haystack)
		var/lena=length(a)
		var/count = 0
		var/list/dat /*: list(num) */ = list()
		while (i < lenh)
			var/found = findtext(haystack, a, i, 0)
			if (found == 0) // Not found
				break
			else
				if (count < SCRIPT_MAX_REPLACEMENTS_ALLOWED)
					dat+=found
					count+=1
				else
					break
			i = found + lena
		if (count == 0)
			return haystack
		var/buf = copytext(haystack,1,dat[1]) // Prefill
		var/lastReadPos = 0
		for (i = 1, i <= count, i++)
			var/precopy = dat[i] - lastReadPos-1
			//internal static unsafe void CharCopy (String target, int targetIndex, String source, int sourceIndex, int count)
			//fixed (char* dest = target, src = source)
			//CharCopy (dest + targetIndex, src + sourceIndex, count);
			//CharCopy (dest + curPos, source + lastReadPos, precopy);
			buf+=copytext(haystack,lastReadPos,precopy)
			lastReadPos = dat[i] + lena
			//CharCopy (dest + curPos, replace, newValue.length);
			buf+=b
		buf+=copytext(haystack,lastReadPos, 0)
		return buf
