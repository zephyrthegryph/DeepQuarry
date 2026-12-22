#define VV_HTML_ENCODE(thing) ( sanitize ? html_encode(thing) : thing )
/// Get displayed variable in VV variable list
/proc/debug_variable(name as num|text, value, level as num, datum/owner, sanitize = TRUE as num, display_flags = NONE as num, mob/viewer) as text //if D is a list, name will be index, and value will be assoc value.
	if(owner)
		if(islist(owner))
			var/list/list_owner = owner
			var/index = name
			if (isnull(value))
				value = list_owner[name]
			else
				name = list_owner[name] //name is really the index until this line
			. = "<li style='backgroundColor:white'>([VV_HREF_TARGET_1V(owner, VV_HK_LIST_EDIT, "E", index)]) ([VV_HREF_TARGET_1V(owner, VV_HK_LIST_CHANGE, "C", index)]) ([VV_HREF_TARGET_1V(owner, VV_HK_LIST_REMOVE, "-", index)]) "
		else
			. = "<li style='backgroundColor:white'>([VV_HREF_TARGET_1V(owner, VV_HK_BASIC_EDIT, "E", name)]) ([VV_HREF_TARGET_1V(owner, VV_HK_BASIC_CHANGE, "C", name)]) ([VV_HREF_TARGET_1V(owner, VV_HK_BASIC_MASSEDIT, "M", name)]) "
	else
		. = "<li>"

	var/name_part = VV_HTML_ENCODE(name)
	if(level > 0 || islist(owner)) //handling keys in assoc lists
		if(istype(name,/datum))
			name_part = "<a href='byond://?_src_=vars;[HREF_TOKEN_PLACEHOLDER];Vars=[REF(name)]'>[VV_HTML_ENCODE(name)] [REF(name)]</a>"
		else if(islist(name))
			var/list/list_value = name
			name_part = "<a href='byond://?_src_=vars;[HREF_TOKEN_PLACEHOLDER];Vars=[REF(name)]'> /list ([length(list_value)]) [REF(name)]</a>"

	. = "[.][name_part] = "

	var/item = _debug_variable_value(name, value, level, owner, sanitize, display_flags, viewer)

	return "[.][item]</li>"

// This is split into a separate proc mostly to make errors that happen not break things too much
/proc/_debug_variable_value(name as num|text, value, level as num, datum/owner, sanitize as num, display_flags as num, mob/viewer) as text
	if(isappearance(value))
		value = get_vv_appearance(value)

	. = span_red("DISPLAY_ERROR:") + " ([value] [REF(value)])" // Make sure this line can never runtime

	if(isnull(value))
		return span_value("null")

	if(istext(value))
		return span_value("\"[VV_HTML_ENCODE(value)]\"")

	if(isicon(value))
		#ifdef VARSICON
		var/icon/icon_value = icon(value)
		var/rnd = rand(1,10000)
		var/rname = "tmp[REF(icon_value)][rnd].png"
		viewer << browse_rsc(icon_value, rname)
		return "(" + span_value("[value]") + ") <img class=icon src=\"[rname]\">"
		#else
		return "/icon (" + span_value("[value]") + ")"
		#endif

	if(isfilter(value))
		var/datum/filter_value = value
		return "/filter (" + span_value("[filter_value.type] [REF(filter_value)]") + ")"

	if(isfile(value))
		return span_value("'[value]'")

	if(istype(value, /datum/record) && level < 2)
		// a profile record shows its fields in place; each edits through the record (its TRACKED_DATA setter)
		var/datum/record/record_value = value
		var/list/fields /*: list(null|text) */ = list()
		for(var/field in record_fields(record_value))
			fields += debug_variable(field, record_value.get_var_by_name(field), level + 1, record_value, sanitize, viewer = viewer)
		return "<a href='byond://?_src_=vars;[HREF_TOKEN_PLACEHOLDER];Vars=[REF(record_value)]'>[record_value.type] [REF(record_value)]</a><ul>[fields.Join()]</ul>"

	if(isdatum(value))
		var/datum/datum_value = value
		return datum_value.debug_variable_value(name, level, owner, sanitize, display_flags)

	if(istype(value, /alist))
		var/alist/alist_value = value
		var/list/items /*: list(null|text) */ = list()

		for(var/key, val in alist_value)
			items += debug_variable(key, val, level + 1, sanitize = sanitize, viewer = viewer)

		return "<a href='byond://?_src_=vars;[HREF_TOKEN_PLACEHOLDER];Vars=[REF(alist_value)]'>/alist ([alist_value.len])</a><ul>[items.Join()]</ul>"

	if(islist(value) || (name in GLOB.vv_special_lists)) // Some special lists aren't detectable as a list through istype
		var/list/list_value = value
		var/list/items /*: list(null|text) */ = list()

		// This is because some lists either don't count as lists or a locate on their ref will return null
		var/link_vars = "Vars=[REF(value)]"
		if(name in GLOB.vv_special_lists)
			link_vars = "Vars=[REF(owner)];special_varname=[name]"

		if (!(display_flags & VV_ALWAYS_CONTRACT_LIST) && list_value.len > 0 && list_value.len <= (IS_NORMAL_LIST(list_value) ? VV_NORMAL_LIST_NO_EXPAND_THRESHOLD : VV_SPECIAL_LIST_NO_EXPAND_THRESHOLD))
			for (var/i in 1 to list_value.len)
				var/key = list_value[i]
				var/val
				if (IS_NORMAL_LIST(list_value) && !isnum(key))
					val = list_value[key]
				if (isnull(val)) // we still want to display non-null false values, such as 0 or ""
					val = key
					key = i

				items += debug_variable(key, val, level + 1, sanitize = sanitize, viewer = viewer)

			return "<a href='byond://?_src_=vars;[HREF_TOKEN_PLACEHOLDER];[link_vars]'>/list ([list_value.len])</a><ul>[items.Join()]</ul>"
		return "<a href='byond://?_src_=vars;[HREF_TOKEN_PLACEHOLDER];[link_vars]'>/list ([list_value.len])</a>"

	// if it's a number, is it a bitflag?
	var/list/valid_bitflags /*: list(text = num) */
	if(!isnum(name))
		valid_bitflags = get_valid_bitflags(name)

	if(!length(valid_bitflags))
		return span_value("[VV_HTML_ENCODE(value)]")

	var/list/flags /*: list(text) */ = list()
	for (var/bit_name in valid_bitflags)
		if (value & valid_bitflags[bit_name])
			flags += bit_name
	if(length(flags))
		return "[VV_HTML_ENCODE(flags.Join(", "))]"
	return "NONE"

/datum/proc/debug_variable_value(name as num|text, level as num, datum/owner, sanitize as num, display_flags as num) as text
	if("[src]" != "[type]") // If we have a name var, let's use it.
		return "<a href='byond://?_src_=vars;[HREF_TOKEN_PLACEHOLDER];Vars=[REF(src)]'>[src] [type] [REF(src)]</a>"
	else
		return "<a href='byond://?_src_=vars;[HREF_TOKEN_PLACEHOLDER];Vars=[REF(src)]'>[type] [REF(src)]</a>"

/matrix/debug_variable_value(name as num|text, level as num, datum/owner, sanitize as num, display_flags as num)
	return span_value("\
			<table class='matrixbrak'><tbody><tr><td class='lbrak'>&nbsp;</td><td>\
			<table class='matrix'>\
			<tbody>\
				<tr><td>[a]</td><td>[d]</td><td>0</td></tr>\
				<tr><td>[b]</td><td>[e]</td><td>0</td></tr>\
				<tr><td>[c]</td><td>[f]</td><td>1</td></tr>\
			</tbody>\
			</table></td><td class='rbrak'>&nbsp;</td></tr></tbody></table>") //TODO link to modify_transform wrapper for all matrices

#undef VV_HTML_ENCODE
