/**
 * For FTP requests. (i.e. downloading runtime logs.)
 *
 * However it'd be ok to use for accessing attack logs and such too, which are even laggier.
 */

/// Browses files under the root one folder at a time and calls `on_chosen` on this client as
/// (path) with the file picked. Nothing waits: each pick asks the next question.
/client/proc/browse_files(root_type=BROWSE_ROOT_ALL_LOGS as num, on_chosen as text, max_iterations=10 as num, list/valid_extensions /*: list(text) */ = list("txt","log","htm", "html", "gz", "json")) as null
	PROC_SLOT(on_chosen)
	// wow why was this ever a parameter
	var/root = "data/logs/"
	switch(root_type)
		if(BROWSE_ROOT_ALL_LOGS)
			root = "data/logs/"
		if(BROWSE_ROOT_CURRENT_LOGS)
			root = GLOB.log_directory
	browse_files_ask(list("root" = root, "path" = root, "left" = max_iterations, "extensions" = valid_extensions), on_chosen)

/client/proc/browse_files_ask(list/state /*: record(root = text, path = text, left = num, extensions = list(text)) */, on_chosen as text) as null
	PROC_SLOT(on_chosen)
	if(state["left"] <= 0)
		return
	var/path = state["path"]
	var/list/choices = flist(path)
	if(path != state["root"])
		choices.Insert(1,"/")
	choices = sortList(choices) + "Download Folder"
	var/mob/answerer = mob
	if(QDELETED(answerer))
		return
	var/datum/prompt/choice/browse_files/ask = request_new(src, /datum/prompt/choice/browse_files)
	ask?.set_on_chosen(on_chosen)
	request_open(ask?.request_set(answerer = answerer, choices = choices, state = state), PROC_REF(browse_files_chosen))

/// One folder level of browse_files(). `state` carries the walk (root, path, steps left, extensions); `on_chosen` is the client proc the
/// file goes to (a proc-ref slot field: set_on_chosen() fills it).
/datum/prompt/choice/browse_files
	title = "Download"
	question = "Choose a file to access:"
	timeout = 0
	var/list/state //: record(root = text, path = text, left = num, extensions = list(text))
	var/on_chosen as text|null

/datum/prompt/choice/browse_files/proc/set_on_chosen(on_chosen as text) as null
	PROC_SLOT(on_chosen)
	src.on_chosen = on_chosen
	tracked_changed(src, nameof(on_chosen))

/// "Download every file in this folder?"; a no goes back to the folder.
/datum/prompt/yes_no/browse_files_folder
	title = "Confirmation"
	timeout = 0
	var/list/state //: record(root = text, path = text, left = num, extensions = list(text))
	/// The walk's browse_files() on_chosen, for going back to the folder (a proc-ref slot field: set_on_chosen() fills it).
	var/on_chosen as text|null

/datum/prompt/yes_no/browse_files_folder/proc/set_on_chosen(on_chosen as text) as null
	PROC_SLOT(on_chosen)
	src.on_chosen = on_chosen
	tracked_changed(src, nameof(on_chosen))

/datum/prompt/yes_no/browse_files_folder/prepare(datum/act/A)
	..()
	var/count = length(flist(state["path"]))
	question = "Are you SURE you want to download all the files in this folder? (This will open [count] prompt[count == 1 ? "" : "s"])"

/client/proc/browse_files_chosen(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/choice/browse_files/ask = A.answer
	var/list/state = ask.state.Copy()
	var/choice = ask.value
	var/path = state["path"]
	state["left"] -= 1
	switch(choice)
		if("/")
			state["path"] = state["root"]
			browse_files_ask(state, ask.on_chosen)
			return
		if("Download Folder")
			var/mob/answerer = mob
			if(QDELETED(answerer))
				return
			var/datum/prompt/yes_no/browse_files_folder/confirm = request_new(src, /datum/prompt/yes_no/browse_files_folder)
			confirm?.set_on_chosen(ask.on_chosen)
			request_open(confirm?.request_set(answerer = answerer, state = state), PROC_REF(browse_files_folder_confirmed))
			return
	path += choice
	if(copytext_char(path, -1) == "/") //chose a directory: go into it
		state["path"] = path
		browse_files_ask(state, ask.on_chosen)
		return
	var/extensions
	for(var/i in state["extensions"])
		if(extensions)
			extensions += "|"
		extensions += "[i]"
	var/regex/valid_ext = new("\\.([extensions])$", "i")
	if( !fexists(path) || !(valid_ext.Find(path)) )
		to_chat(src, span_red("Error: browse_files(): File not found/Invalid file([path])."))
		return
	PLANNED_CALL(src, ask.on_chosen)(path)

/client/proc/browse_files_folder_confirmed(datum/act/request/A) as null
	if(!A.answer)
		return
	var/datum/prompt/yes_no/browse_files_folder/ask = A.answer
	var/list/state = ask.state.Copy()
	if(!ask.value)
		browse_files_ask(state, ask.on_chosen)
		return
	for(var/file in flist(state["path"]))
		src << ftp(state["path"] + file)

#define FTPDELAY (20 SECONDS) // delay to discourage spam
#define ADMIN_FTPDELAY_MODIFIER 0.5 //Admins get to spam files faster since we ~trust~ them!
/* This proc is a failsafe to prevent spamming of file requests.
	It is just a timer that only permits a download every FTPDELAY.
	This can be changed by modifying FTPDELAY's value above.

	PLEASE USE RESPONSIBLY, Some log files can reach sizes of 4MB! */
/client/proc/file_spam_check() as num
	var/time_to_wait = GLOB.fileaccess_timer - TIME_NOW(CLOCK_WORLD)
	if(time_to_wait > 0)
		to_chat(src, span_red("Error: file_spam_check(): Spam. Please wait [DisplayTimeText(time_to_wait)]."))
		return TRUE
	var/delay = FTPDELAY
	if(holder)
		delay *= ADMIN_FTPDELAY_MODIFIER
	GLOB.fileaccess_timer = (TIME_NOW(CLOCK_WORLD) + (delay))
	return FALSE
#undef FTPDELAY
#undef ADMIN_FTPDELAY_MODIFIER

/**
 * Takes a directory and returns every file within every sub directory.
 * If extensions_filter is provided then only files that end in that extension are given back.
 * If extensions_filter is a list, any file that matches at least one entry is given back.
 */
/proc/pathwalk(path as text, extensions_filter /*: text|list(text)|null */) as /list /*returns: list(text)*/
	var/list/jobs = list(path)
	var/list/filenames /*: list(text) */ = list()

	while(jobs.len)
		var/current_dir = pop(jobs)
		var/list/new_filenames /*: list(text) */ = flist(current_dir)
		for(var/new_filename in new_filenames)
			// if filename ends in / it is a directory, append to currdir
			if(findtext(new_filename, "/", -1))
				jobs += "[current_dir][new_filename]"
				continue
			// filename extension filtering
			if(extensions_filter)
				if(islist(extensions_filter))
					for(var/allowed_extension in extensions_filter)
						if(endswith(new_filename, allowed_extension))
							filenames += "[current_dir][new_filename]"
							break
				else if(endswith(new_filename, extensions_filter))
					filenames += "[current_dir][new_filename]"
			else
				filenames += "[current_dir][new_filename]"
	return filenames

/proc/pathflatten(path as text) as text
	return replacetext(path, "/", "_")

/**
 * Sanitizes the name of each node in the path.
 *
 * Im case you are wondering when to use this proc and when to use SANITIZE_FILENAME,
 *
 * You use SANITIZE_FILENAME to sanitize the name of a file [e.g. example.txt]
 *
 * You use sanitize_filepath sanitize the path of a file [e.g. root/node/example.txt]
 *
 * If you use SANITIZE_FILENAME to sanitize a file path things will break.
 */
/proc/sanitize_filepath(path as text) as text
	. = ""
	var/delimiter = "/" //Very much intentionally hardcoded
	var/list/all_nodes /*: list(text) */ = splittext(path, delimiter)
	for(var/node in all_nodes)
		if(.)
			. += delimiter // Add the delimiter before each successive node.
		. += SANITIZE_FILENAME(node)
