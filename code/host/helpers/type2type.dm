/*
 * Holds procs designed to change one type of value, into another.
 * Contains:
 * 			file2list
 *			type2top
 *			hex2num & num2hex
 *			file2list
 *			angle2dir
 */

//returns a string the last bit of a type, without the preceeding '/'
/proc/type2top(the_type /*: path */) as text
	//handle the builtins manually
	if(!ispath(the_type))
		return
	switch(the_type)
		if(/datum)
			return "datum"
		if(/atom)
			return "atom"
		if(/obj)
			return "obj"
		if(/mob)
			return "mob"
		if(/area)
			return "area"
		if(/turf)
			return "turf"
		else //regex everything else (works for /proc too)
			return lowertext(replacetext("[the_type]", "[type2parent(the_type)]/", ""))

/proc/text2numlist(text as text, delimiter="\n" as text) as /list /*returns: list(num)*/
	var/list/num_list /*: list(num) */ = list()
	for(var/x in splittext(text, delimiter))
		num_list += text2num(x)
	return num_list

//Splits the text of a file at seperator and returns them in a list.
//returns an empty list if the file doesn't exist
/world/proc/file2list(filename /*: /file|text */, seperator="\n" as text, trim = TRUE as num) as /list /*returns: list(text)*/
	if (trim)
		return splittext(trim(file2text(filename)),seperator)
	return splittext(file2text(filename),seperator)

// Turns a direction into text
/proc/num2dir(direction as num) as num
	switch (direction)
		if (1.0) return NORTH
		if (2.0) return SOUTH
		if (4.0) return EAST
		if (8.0) return WEST
		else
			log_world("UNKNOWN DIRECTION: [direction]")

// Turns a direction into text
/proc/dir2text(direction as num) as text
	switch (direction)
		if (NORTH)  return "north"
		if (SOUTH)  return "south"
		if (EAST)  return "east"
		if (WEST)  return "west"
		if (NORTHEAST)  return "northeast"
		if (SOUTHEAST)  return "southeast"
		if (NORTHWEST)  return "northwest"
		if (SOUTHWEST)  return "southwest"
		if (UP)  return "up"
		if (DOWN)  return "down"

// Turns text into proper directions
/proc/text2dir(direction as num) as num
	switch (uppertext(direction))
		if ("NORTH")     return 1
		if ("SOUTH")     return 2
		if ("EAST")      return 4
		if ("WEST")      return 8
		if ("NORTHEAST") return 5
		if ("NORTHWEST") return 9
		if ("SOUTHEAST") return 6
		if ("SOUTHWEST") return 10

// Turns a direction into text showing all bits set
/proc/dirs2text(direction as num) as text
	if(!direction)
		return ""
	var/list/dirs /*: list(text) */ = list()
	if(direction & NORTH)
		dirs += "NORTH"
	if(direction & SOUTH)
		dirs += "SOUTH"
	if(direction & EAST)
		dirs += "EAST"
	if(direction & WEST)
		dirs += "WEST"
	if(direction & UP)
		dirs += "UP"
	if(direction & DOWN)
		dirs += "DOWN"
	return dirs.Join(" ")

//Converts an angle (degrees) into a ss13 direction
GLOBAL_LIST_INIT(modulo_angle_to_dir, list(NORTH,NORTHEAST,EAST,SOUTHEAST,SOUTH,SOUTHWEST,WEST,NORTHWEST)) //: list(num)
#define angle2dir(X) (GLOB.modulo_angle_to_dir[round((((X%360)+382.5)%360)/45)+1])

/proc/angle2dir_cardinal(degree as num) as num
	degree = SIMPLIFY_DEGREES(degree)
	switch(round(degree, 0.1))
		if(315.5 to 360, 0 to 45.5)
			return NORTH
		if(45.6 to 135.5)
			return EAST
		if(135.6 to 225.5)
			return SOUTH
		if(225.6 to 315.5)
			return WEST

//returns the north-zero clockwise angle in degrees, given a direction
/proc/dir2angle(D /*: num */) as num
	switch(D)
		if(NORTH)
			return 0
		if(SOUTH)
			return 180
		if(EAST)
			return 90
		if(WEST)
			return 270
		if(NORTHEAST)
			return 45
		if(SOUTHEAST)
			return 135
		if(NORTHWEST)
			return 315
		if(SOUTHWEST)
			return 225
		else
			return null

// Converts a blend_mode constant to one acceptable to icon.Blend()
/proc/blendMode2iconMode(blend_mode as num) as num
	switch (blend_mode)
		if (BLEND_MULTIPLY) return ICON_MULTIPLY
		if (BLEND_ADD)      return ICON_ADD
		if (BLEND_SUBTRACT) return ICON_SUBTRACT
		else                return ICON_OVERLAY

// Converts a rights bitfield into a string: each right's name, in this order (the text admin rank tools and logs show).
/proc/rights2text(rights as num, seperator="" as text, prefix = "+" as text) as text
	var/static/list/right_names /*: list(list(num|text)) */ = list(
		list(R_BUILDMODE, "BUILDMODE"),
		list(R_ADMIN, "ADMIN"),
		list(R_BAN, "BAN"),
		list(R_FUN, "FUN"),
		list(R_SERVER, "SERVER"),
		list(R_DEBUG, "DEBUG"),
		list(R_POSSESS, "POSSESS"),
		list(R_PERMISSIONS, "PERMISSIONS"),
		list(R_STEALTH, "STEALTH"),
		list(R_REJUVINATE, "REJUVINATE"),
		list(R_VAREDIT, "VAREDIT"),
		list(R_SOUNDS, "SOUND"),
		list(R_SPAWN, "SPAWN"),
		list(R_MOD, "MODERATOR"),
		list(R_EVENT, "EVENT"),
		list(R_MENTOR, "MENTOR"),
		list(R_DBRANKS, "DBRANKS"))
	seperator += prefix
	for(var/list/row as anything in right_names)
		if(rights & row[1])
			. += "[seperator][row[2]]"
	if(!.)
		. = "NONE"
	return .

// Converts a hexadecimal color (e.g. #FF0050) to a list of numbers for red, green, and blue (e.g. list(255,0,80) ).
/proc/hex2rgb(hex as text) /*returns: list(num)*/
	READS_FROM()
	// Strips the starting #, in case this is ever supplied without one, so everything doesn't break.
	if(findtext(hex,"#",1,2))
		hex = copytext(hex, 2)
	return list(hex2rgb_r(hex), hex2rgb_g(hex), hex2rgb_b(hex))

/// `colour` ("#rrggbb") with channel `channel` (1 red, 2 green, 3 blue) set to `value`, rounded and clamped to 0-255.
/proc/colour_set_channel(colour as text, channel as num, value /*: num */) as text
	var/list/channels /*: list(num) */ = hex2rgb(colour)
	channels[channel] = clamp(round(value), 0, 255)
	return rgb(channels[1], channels[2], channels[3])

// The three procs below require that the '#' part of the hex be stripped, which hex2rgb() does automatically.
/proc/hex2rgb_r(hex as text) as num
	READS_FROM()
	var/hex_to_work_on = copytext(hex,1,3)
	return hex2num(hex_to_work_on)

/proc/hex2rgb_g(hex as text) as num
	READS_FROM()
	var/hex_to_work_on = copytext(hex,3,5)
	return hex2num(hex_to_work_on)

/proc/hex2rgb_b(hex as text) as num
	READS_FROM()
	var/hex_to_work_on = copytext(hex,5,7)
	return hex2num(hex_to_work_on)

/**
 * Convert HSL to RGB
 */
/proc/hsl2rgb(hue as num, saturation as num, lightness as num) as /list /*returns: list(num)*/
	var/red
	var/green
	var/blue

	if(saturation == 0)
		red   = lightness * 255
		green = red
		blue  = red
	else
		var/a;var/b;
		if(lightness < 0.5)
			b = lightness * (1 + saturation)
		else
			b = (lightness + saturation) - (saturation * lightness)
		a = 2 * lightness - b

		red   = round(255 * hue2rgb(a, b, hue + (1/3)), 1)
		green = round(255 * hue2rgb(a, b, hue),         1)
		blue  = round(255 * hue2rgb(a, b, hue - (1/3)), 1)

	return list(red, green, blue)

/**
 * Convert hue to RGB
 */
/proc/hue2rgb(a as num, b as num, hue as num) as num
	if(hue < 0)
		hue++
	else if(hue > 1)
		hue--
	if(6*hue < 1)
		return (a + (b - a) * 6 * hue)
	if(2*hue < 1)
		return b
	if(3*hue < 2)
		return (a + (b - a) * ((2 / 3) - hue) * 6)
	return a

// heat2color functions. Adapted from: http://www.tannerhelland.com/4435/convert-temperature-rgb-algorithm-code/
/proc/heat2color(temp as num) as text
	return rgb(heat2color_r(temp), heat2color_g(temp), heat2color_b(temp))

/proc/heat2color_r(temp as num) as num
	temp /= 100
	if(temp <= 66)
		. = 255
	else
		. = max(0, min(255, 329.698727446 * (temp - 60) ** -0.1332047592))

/proc/heat2color_g(temp as num) as num
	temp /= 100
	if(temp <= 66)
		. = max(0, min(255, 99.4708025861 * log(temp) - 161.1195681661))
	else
		. = max(0, min(255, 288.1221695283 * ((temp - 60) ** -0.0755148492)))

/proc/heat2color_b(temp as num) as num
	temp /= 100
	if(temp >= 66)
		. = 255
	else
		if(temp <= 16)
			. = 0
		else
			. = max(0, min(255, 138.5177312231 * log(temp - 10) - 305.0447927307))

/**
 * Assumes format #RRGGBB #rrggbb
 */
/proc/color_hex2num(A as text) as num
	if(!A || length(A) != length_char(A))
		return 0
	var/R = hex2num(copytext(A, 2, 4))
	var/G = hex2num(copytext(A, 4, 6))
	var/B = hex2num(copytext(A, 6, 8))
	return R+G+B

/**
 *! Word of warning:
 *  Using a matrix like this as a color value will simplify it back to a string after being set.
 */
/proc/color_hex2color_matrix(string as text) as /list /*returns: list(num)*/
	var/length = length(string)
	if((length != 7 && length != 9) || length != length_char(string))
		return COLOR_MATRIX_IDENTITY
	var/r = hex2num(copytext(string, 2, 4)) / 255
	var/g = hex2num(copytext(string, 4, 6)) / 255
	var/b = hex2num(copytext(string, 6, 8)) / 255
	var/a = 1
	if(length == 9)
		a = hex2num(copytext(string, 8, 10)) / 255
	if(!isnum(r) || !isnum(g) || !isnum(b) || !isnum(a))
		return COLOR_MATRIX_IDENTITY
	return list(
		r,0,0,0,0,
		g,0,0,0,0,
		b,0,0,0,0,
		a,0,0,0,0,
	)

/**
 * Will drop all values not on the diagonal.
 */
/proc/color_matrix2color_hex(list/the_matrix /*: list(num) */) as text
	if(!istype(the_matrix) || the_matrix.len != 20)
		return "#ffffffff"
	return rgb(
		the_matrix[1]  * 255, // R
		the_matrix[6]  * 255, // G
		the_matrix[11] * 255, // B
		the_matrix[16] * 255, // A
	)

// Very ugly, BYOND doesn't support unix time and rounding errors make it really hard to convert it to BYOND time.
// returns "YYYY-MM-DD" by default
//Takes a string and a datum
//The string is well, obviously the string being checked
//The datum is used as a source for var names, to check validity
//Otherwise every single word could technically be a variable!
/proc/string2listofvars(t_string as text, datum/var_source) as /list /*returns: list(text)*/
	if(!t_string || !var_source)
		return list()

	. = list()

	var/var_found = findtext(t_string,"\[") //Not the actual variables, just a generic "should we even bother" check
	if(var_found)
		//Find var names

		// "A dog said hi [name]!"
		// splittext() --> list("A dog said hi ","name]!"
		// jointext() --> "A dog said hi name]!"
		// splittext() --> list("A","dog","said","hi","name]!")

		t_string = replacetext(t_string,"\[","\[ ")//Necessary to resolve "word[var_name]" scenarios
		var/list/list_value /*: list(text) */ = splittext(t_string,"\[")
		var/intermediate_stage = jointext(list_value, null)

		list_value = splittext(intermediate_stage," ")
		for(var/value in list_value)
			if(findtext(value,"]"))
				value = splittext(value,"]") //"name]!" --> list("name","!")
				for(var/A in value)
					if((A in var_source.vars))
						. += A

/proc/get_end_section_of_type(type /*: path */) as text
	var/strtype = "[type]"
	var/delim_pos = findlasttext(strtype, "/")
	if(delim_pos == 0)
		return strtype
	return copytext(strtype, delim_pos)

// Concatenates a list of strings into a single string.  A seperator may optionally be provided.
/proc/list2text(list/ls /*: list(text) */, sep as text) as text
	if (ls.len <= 1) // Early-out code for empty or singleton lists.
		return ls.len ? ls[1] : ""

	var/l = ls.len // Made local for sanic speed.
	var/i = 0      // Incremented every time a list index is accessed.

	if (sep != null)
		// Macros expand to long argument lists like so: sep, ls[++i], sep, ls[++i], sep, ls[++i], etc...
		#define S1  sep, ls[++i]
		#define S4  S1,  S1,  S1,  S1
		#define S16 S4,  S4,  S4,  S4
		#define S64 S16, S16, S16, S16

		. = "[ls[++i]]" // Make sure the initial element is converted to text.

		// Having the small concatenations come before the large ones boosted speed by an average of at least 5%.
		if (l-1 & 0x01) // 'i' will always be 1 here.
			. = text("[][][]", ., S1) // Append 1 element if the remaining elements are not a multiple of 2.
		if (l-i & 0x02)
			. = text("[][][][][]", ., S1, S1) // Append 2 elements if the remaining elements are not a multiple of 4.
		if (l-i & 0x04)
			. = text("[][][][][][][][][]", ., S4) // And so on....
		if (l-i & 0x08)
			. = text("[][][][][][][][][][][][][][][][][]", ., S4, S4)
		if (l-i & 0x10)
			. = text("[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]", ., S16)
		if (l-i & 0x20)
			. = text("[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]\
						[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]", ., S16, S16)
		if (l-i & 0x40)
			. = text("[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]\
						[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]\
						[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]\
						[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]", ., S64)
		while (l > i) // Chomp through the rest of the list, 128 elements at a time.
			. = text("[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]\
						[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]\
						[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]\
						[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]\
						[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]\
						[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]\
						[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]\
						[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]", ., S64, S64)

		#undef S64
		#undef S16
		#undef S4
		#undef S1
	else
		// Macros expand to long argument lists like so: ls[++i], ls[++i], ls[++i], etc...
		#define S1  ls[++i]
		#define S4  S1,  S1,  S1,  S1
		#define S16 S4,  S4,  S4,  S4
		#define S64 S16, S16, S16, S16

		. = "[ls[++i]]" // Make sure the initial element is converted to text.

		if (l-1 & 0x01) // 'i' will always be 1 here.
			. += S1 // Append 1 element if the remaining elements are not a multiple of 2.
		if (l-i & 0x02)
			. = text("[][][]", ., S1, S1) // Append 2 elements if the remaining elements are not a multiple of 4.
		if (l-i & 0x04)
			. = text("[][][][][]", ., S4) // And so on...
		if (l-i & 0x08)
			. = text("[][][][][][][][][]", ., S4, S4)
		if (l-i & 0x10)
			. = text("[][][][][][][][][][][][][][][][][]", ., S16)
		if (l-i & 0x20)
			. = text("[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]", ., S16, S16)
		if (l-i & 0x40)
			. = text("[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]\
						[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]", ., S64)
		while (l > i) // Chomp through the rest of the list, 128 elements at a time.
			. = text("[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]\
						[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]\
						[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]\
						[][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][][]", ., S64, S64)

		#undef S64
		#undef S16
		#undef S4
		#undef S1

// Converts a string into a list by splitting the string at each delimiter found. (discarding the seperator)
/proc/text2list(text as text, delimiter="\n" as text) as /list /*returns: list(text)*/
	var/delim_len = length(delimiter)
	if (delim_len < 1)
		return list(text)

	. = list()
	var/last_found = 1
	var/found

	do
		found       = findtext(text, delimiter, last_found, 0)
		.          += copytext(text, last_found, found)
		last_found  = found + delim_len
	while (found)

/proc/type2parent(child /*: path */) /*returns: path*/
	READS_FROM()
	var/string_type = "[child]"
	var/last_slash = findlasttext(string_type, "/")
	if (last_slash != 1)
		return text2type(copytext(string_type, 1, last_slash))
	switch (child)
		if (/datum)
			return null
		if (/obj, /mob)
			return /atom/movable
		if (/area, /turf)
			return /atom
		else
			return /datum

/// The type `child` inherits from, honouring `parent_type` (/datum/prompt sets parent_type = /datum/request, so its parent is /datum/request,
/// not /datum). type2parent() splits the path text and is right only for a type that does not set parent_type; anything that walks the
/// inheritance chain (declaration tables, proc lookups) uses this one.
/proc/type_parent_of(child /*: /obj/item|path|text */) /*returns: path*/
	if(!ispath(child, /datum) || child == /datum)
		return null
	var/datum/typed /*: path /datum */ = child
	return initial(typed.parent_type)


//checks if a file exists and contains text
//returns text as a string if these conditions are met
/proc/safe_file2text(filename /*: text */, error_on_invalid_return = TRUE as num) as text
	try
		if(fexists(filename))
			. = file2text(filename)
			if(!. && error_on_invalid_return)
				log_world("## ERROR File empty ([filename])")
		else if(error_on_invalid_return)
			log_world("## ERROR File not found ([filename])")
	catch(var/exception/E)
		if(error_on_invalid_return)
			log_world("## ERROR Exception when loading file as string: [E]")
			log_runtime(E)


/// Return html to load a url.
/// for use inside of browse() calls to html assets that might be loaded on a cdn.
/proc/url2htmlloader(url as text) as text
	return {"<html><head><meta http-equiv="refresh" content="0;URL='[url]'"/></head><body onLoad="parent.location='[url]'"></body></html>"}

/proc/path2text_list(list/L /*: list(path) */) as /list /*returns: list(text = path|text)*/
	. = list()
	for(var/key in L)
		var/text = "[key]"
		if(!isnull(L[text]))
			.[text] = L[text]
			continue
		if(!isnull(L[key]))
			.[text] = L[key]
			continue
		if(!isnull(text))
			.[text] = ""

/proc/check_list_copy(i) /*returns: param(i)|nested(num|text|path|/datum|/client|/file|/icon|/proc|null)*/
	if(islist(i))
		var/list/l = i
		return l.Copy()
	return i

//		if(SLOT_LEGCUFFED)
//			return pick(BP_L_LEG, BODY_ZONE_R_LEG)
