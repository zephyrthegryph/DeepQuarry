// Shared helpers of the question layer (doc/rewrite/final_api.html section 13, "Requests, prompts and workflows"). Every question is a
// /datum/prompt request (open_request()); a question that asks several things in a row is a question sequence (sequence.dm), an op asks
// with asks(). What is left here is the weak handle a question holds its asker and subject by, and the shared questions.

// ---------------------------------------------------------------- weak arguments

/// A value held while a question is open: a client as its ckey, a datum as a handle, anything else as it is.
/proc/rerun_wrap(value /*: /datum */) /*returns: param(value)|text|record(rerun_h = num|text)*/
	if(istype(value, /client))
		var/client/C = value
		return "ckey:[C.ckey]"
	if(isdatum(value))
		return list("rerun_h" = handle_of(value))
	return value

/proc/rerun_unwrap(value) /*returns: param(value)|/datum|/client*/
	if(istext(value) && copytext(value, 1, 6) == "ckey:")
		return GLOB.directory[copytext(value, 6)]
	if(islist(value) && length(value) == 1 && value["rerun_h"])
		return handle_get(value["rerun_h"])
	return value

// ---------------------------------------------------------------- shared questions

/// A name typed into one of the asker's vars (a bot assembly's created_name, a label). The user must still be next to the atom and able.
/datum/prompt/text/name_var
	name_text = TRUE
	encode = FALSE
	ask_flags = ASK_ADJACENT | ASK_CAPABLE
	max_len = MAX_NAME_LEN
	/// The var of the asking atom the name goes into.
	var/var_name //: text|null

/// Asks for a new name and stores it in `var_name`.
/atom/proc/ask_name_var(mob/user, var_name = "created_name" as text, message = "Enter new robot name" as text, max_length = MAX_NAME_LEN as num) as null
	open_request(src, /datum/prompt/text/name_var, PROC_REF(name_var_entered), answerer = user, question = message, title = name, default = get_var_by_name(var_name), max_len = max_length, var_name = var_name)

/atom/proc/name_var_entered(datum/act/request/A) as null
	var/datum/prompt/text/name_var/asked = A.answer
	if(!asked)
		return
	var/value = sanitizeSafe(asked.value, asked.max_len)
	if(value)
		set_var_by_name(asked.var_name, value)

/// The types under `root` whose path contains `text` (a type picker's matches).
/proc/typepaths_matching(text as text, root /*: path */) as /list /*returns: list(path)*/
	READS_FROM() // reads the type tree, which no state changes at run time
	var/list/matches = list()
	for(var/path in typesof(root))
		if(findtext("[path]", text))
			matches += path
	return matches
