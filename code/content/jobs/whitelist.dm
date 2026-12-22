CAPABILITIES(/datum/whitelist_editor)
	op("reload_alienwhitelist", ui_act("reload_alienwhitelist"), then(PROC_REF(ui_act_reload_alienwhitelist)))
	op("reload_jobwhitelist", ui_act("reload_jobwhitelist"), then(PROC_REF(ui_act_reload_jobwhitelist)))
	interface("WhitelistEdit", rights = R_ADMIN)
	ui_shape(alienwhitelist = map_of(schema_text(), nullable(list_of(schema_text()))), languagewhitelist = map_of(schema_text(), nullable(list_of(schema_text()))), robotwhitelist = map_of(schema_text(), nullable(list_of(schema_text()))), jobwhitelist = map_of(schema_text(), nullable(list_of(schema_text()))), species_with_whitelist = list_of(schema_text()), language_with_whitelist = list_of(schema_text()), robot_with_whitelist = list_of(schema_text()), jobs_with_whitelist = list_of(schema_text()))
	op("add_alienwhitelist", ui_act("add_alienwhitelist", arg("ckey", schema_text(4096)), arg("role", schema_text(4096)), arg("type", schema_text(4096))), needs(req(PROC_REF(req_whitelist_request)), req(PROC_REF(req_whitelist_role))), then(PROC_REF(ui_act_add_alienwhitelist)))
	op("remove_alienwhitelist", ui_act("remove_alienwhitelist", arg("ckey", schema_text(4096)), arg("role", schema_text(4096)), arg("type", schema_text(4096))), needs(req(PROC_REF(req_whitelist_request))), then(PROC_REF(ui_act_remove_alienwhitelist)))

#define WHITELISTFILE "data/whitelist.txt"
#define VALID_KINDS list("job", "species", "language", "robot")

GLOBAL_LIST_EMPTY(whitelist) //: list(text)
GLOBAL_LIST_EMPTY(job_whitelist) //: list(text = list(text))
GLOBAL_LIST_EMPTY(alien_whitelist) //: list(text = list(text))
GLOBAL_LIST_EMPTY(language_whitelist) //: list(text = list(text))
GLOBAL_LIST_EMPTY(robot_whitelist) //: list(text = list(text))

ADMIN_VERB(open_whitelist_editor, R_ADMIN|R_SERVER, "Open Whitelist Editor", "Opens the editor for alien- and jobwhitelists.", ADMIN_CATEGORY_SERVER_CONFIG)
	if(admin_can(user, 0))
		rel_set(admin_holder_of(user), nameof(/datum/admins::whitelist_editor), new /datum/whitelist_editor())
		admin_holder_of(user).whitelist_editor.tgui_interact(user.mob)

/datum/whitelist_editor

/// /datum/whitelist_editor's window data.
/datum/whitelist_editor/ui_data(datum/act/eval/A)
	var/list/data /*: list(text = list(text = list(text))) */ = list(
		"alienwhitelist" = GLOB.alien_whitelist,
		"languagewhitelist" = GLOB.language_whitelist,
		"robotwhitelist" = GLOB.robot_whitelist,
		"jobwhitelist" = GLOB.job_whitelist
	)

	return data

/datum/whitelist_editor/ui_static_data(datum/act/eval/A)
	var/list/whitelist_jobs /*: list(text) */ = list()
	for(var/datum/job/our_job in job_occupations())
		if(our_job.whitelist_only)
			whitelist_jobs += our_job.title

	var/list/whitelisted_language /*: list(text) */ = list()
	for(var/language, value in GLOB.all_languages)
		var/datum/language/current_lang = value
		if(current_lang.flags & WHITELISTED)
			whitelisted_language += language

	var/list/data /*: list(text = list(text)) */ = list(
		"species_with_whitelist" = GLOB.whitelisted_species,
		"language_with_whitelist" = whitelisted_language,
		"robot_with_whitelist" = GLOB.whitelisted_module_types,
		"jobs_with_whitelist" = whitelist_jobs
	)

	return data

/// Refusals shared by the add and remove ops: no database, a malformed ckey, an unknown kind. Null allows.
/datum/whitelist_editor/proc/req_whitelist_request(datum/act/op/A) as text
	if(!CONFIG_GET(flag/sql_enabled))
		return "This action is not supported while the database is disabled. Please edit [global.config.directory]/alienwhitelist.txt."
	var/ckey = A.args["ckey"]
	if(ckey != ckey(ckey))
		return "Error, invalid ckey. Did you enter the key?"
	if(!(A.args["type"] in VALID_KINDS))
		return "Error, invalid type entered."
	return null

/// The role named must exist and be a whitelisted one of its kind. Null allows.
/datum/whitelist_editor/proc/req_whitelist_role(datum/act/op/A) as text
	var/role = A.args["role"]
	switch(A.args["type"])
		if("job")
			var/datum/job/job = SSjob.get_job(role)
			if(!job)
				return "Error, invalid job entered. Check spelling and capitalization."
			if(!job.whitelist_only)
				return "Error, job \"[role]\" is not a whitelist job."
		if("species")
			if(!(role in GLOB.playable_species))
				return "Error, invalid species entered. Check spelling and capitalization."
			if(!(role in GLOB.whitelisted_species))
				return "Error, species \"[role]\" is not a whitelist species."
		if("language")
			var/datum/language/chosen_language = GLOB.all_languages[role]
			if(!chosen_language)
				return "Error, invalid language entered. Check spelling and capitalization."
			if(!(chosen_language.flags & WHITELISTED))
				return "Error, language \"[role]\" is not a whitelist language."
		if("robot")
			if(!(role in GLOB.robot_modules))
				return "Error, invalid robot module entered. Check spelling and capitalization."
			if(!(role in GLOB.whitelisted_module_types))
				return "Error, robot module \"[role]\" is not a whitelist robot module."
	return null

/datum/whitelist_editor/proc/ui_act_add_alienwhitelist(datum/act/op/A, ckey_arg as text, role_arg as text, type as text) as num
	var/mob/user = A.actor
	var/ckey = ckey_arg
	var/kind = type
	var/role = role_arg
	// io_job: the result is reported to the admin when it arrives.
	io_job(null, /datum/io_backend/sql,
		"INSERT INTO [format_table_name("whitelist")] (ckey, kind, entry) VALUES (:ckey, :kind, :entry)",
		list("ckey" = ckey, "kind" = kind, "entry" = role),
		/proc/whitelist_edit_done, user.ckey, "add [ckey] to the [role] [kind] whitelist", "added [ckey]'s [role] entry to [kind] whitelsit.")
	return TRUE

/datum/whitelist_editor/proc/ui_act_remove_alienwhitelist(datum/act/op/A, ckey_arg as text, role_arg as text, type as text) as num
	var/mob/user = A.actor
	var/ckey = ckey_arg
	var/kind = type
	var/role = role_arg
	io_job(null, /datum/io_backend/sql,
		"DELETE FROM [format_table_name("whitelist")] WHERE ckey = :ckey AND kind = :kind AND entry = :entry",
		list("ckey" = ckey, "kind" = kind, "entry" = role),
		/proc/whitelist_edit_done, user.ckey, "remove [ckey] from the [role] [kind] whitelist", "removed [ckey]'s [role] entry from [kind] whitelsit.")
	return TRUE

/datum/whitelist_editor/proc/ui_act_reload_alienwhitelist(datum/act/op/A) as num
	reload_alienwhitelist()
	return OP_OK

/datum/whitelist_editor/proc/ui_act_reload_jobwhitelist(datum/act/op/A) as num
	reload_jobwhitelist()
	return OP_OK

/// io_job() callback for the whitelist editor's writes: reports and logs the outcome.
/proc/whitelist_edit_done(list/result, error as text, admin_ckey as text, what, done_message as text) as null
	var/client/C = GLOB.directory[admin_ckey]
	if(error)
		log_sql("Error while trying to [what]: [error]")
		if(C)
			to_chat(C, span_warning("Error while trying to [what]. Please review SQL logs."))
		return
	log_and_message_admins(done_message, C?.mob)

/proc/load_whitelist() as null
	GLOB.whitelist = world.file2list(WHITELISTFILE)
	if(!GLOB.whitelist.len)	GLOB.whitelist = null

/proc/check_whitelist(mob/M /*rank*/) as num
	READS_FROM() // the whitelist is an admin record, not round state
	if(!CONFIG_GET(flag/usewhitelist)) //I guess this is an override for the blanket whitelist system.
		return 1
	if(!read_once(GLOB.whitelist))
		return 0
	return read_once("[M.ckey]" in GLOB.whitelist) ? 1 : 0

/// Loads the alien whitelists: from the database (io_job; the lists are replaced when the rows
/// arrive) or from the config file.
/proc/load_alienwhitelist(dbfail = FALSE as num) as null
	if (CONFIG_GET(flag/sql_enabled) && !dbfail)
		io_job(null, /datum/io_backend/sql, "SELECT ckey, entry, kind FROM [format_table_name("whitelist")] WHERE kind IN ('species', 'language', 'robot')", null, /proc/alienwhitelist_rows_arrived)
		return
	else
		GLOB.alien_whitelist.Cut()
		GLOB.language_whitelist.Cut()
		GLOB.robot_whitelist.Cut()
		var/text = file2text("[global.config.directory]/alienwhitelist.txt")
		if (!text)
			log_world("Failed to load [global.config.directory]/alienwhitelist.txt")
		else
			var/list/lines = splittext(text, "\n") // Now we've got a bunch of "ckey = something" strings in a list
			for(var/line in lines)
				var/list/data_entry /*: list(text) */ = splittext(line, " - ") // Split it on the dash into left and right
				if(LAZYLEN(data_entry) != 3)
					WARNING("Alien whitelist entry is invalid: [line]") // If we didn't end up with a left and right, the line is bad
					continue
				var/key = data_entry[2]
				if(key != ckey(key))
					WARNING("Alien whitelist entry appears to have key, not ckey: [line]") // The key contains invalid ckey characters
					continue
				var/type = data_entry[1]
				switch(type)
					if("species")
						LAZYADD(GLOB.alien_whitelist[key], data_entry[3])
					if("language")
						LAZYADD(GLOB.language_whitelist[key], data_entry[3])
					if("robot")
						LAZYADD(GLOB.robot_whitelist[key], data_entry[3])
					else
						WARNING("Alien whitelist entry type is invalid: [line]")
						return

	#ifdef TESTING
	var/msg = "Alienwhitelist Built:\n"
	for(var/key in GLOB.alien_whitelist)
		msg += "\t[key]:\n"
		for(var/value in GLOB.alien_whitelist[key])
			msg += "\t\t- [value]\n"
	testing(msg)
	#endif

/proc/reload_alienwhitelist() as null
	load_alienwhitelist()

/// io_job() callback: replaces the alien whitelists with the database's rows.
/proc/alienwhitelist_rows_arrived(list/result, error as text) as null
	if(error)
		message_admins("Error loading alienwhitelist from database. Loading from [global.config.directory]/alienwhitelist.txt.")
		log_sql("Error loading alienwhitelist from database ([error]). Loading from [global.config.directory]/alienwhitelist.txt.")
		load_alienwhitelist(dbfail = TRUE)
		return
	GLOB.alien_whitelist.Cut()
	GLOB.language_whitelist.Cut()
	GLOB.robot_whitelist.Cut()
	for(var/list/row as anything in result["rows"])
		var/ckey = row[1]
		var/entry = row[2]
		switch(row[3])
			if("species")
				LAZYADD(GLOB.alien_whitelist[ckey], entry)
			if("language")
				LAZYADD(GLOB.language_whitelist[ckey], entry)
			if("robot")
				LAZYADD(GLOB.robot_whitelist[ckey], entry)

MSG_DEF_SELF(join/not_whitelisted_species, "You are not whitelisted to play that species.")
MSG_DEF_SELF(join/not_whitelisted_job, "You are not whitelisted for that job.")

/// Why client C may not play `species`, or null (admission.md D7: a whitelist is a requirement with a reason, not a boolean).
/// Admins and an unused whitelist pass; so does a species that isn't whitelisted.
/proc/alien_whitelist_refusal(client/C, datum/species/species) /*returns: path*/
	if(whitelist_overrides(C))
		return null
	if(!C || !species)
		return /datum/msg/join/not_whitelisted_species
	if(!(species.spawn_flags & SPECIES_IS_WHITELISTED))
		return null
	var/list/our_whitelists /*: list(text) */ = GLOB.alien_whitelist[C.ckey]
	if(("All" in our_whitelists) || (species.name in our_whitelists))
		return null
	return /datum/msg/join/not_whitelisted_species

/// Loads the job whitelist: from the database (io_job; replaced when the rows arrive) or the file.
/proc/load_jobwhitelist(dbfail = FALSE as num) as null
	if (CONFIG_GET(flag/sql_enabled) && !dbfail)
		io_job(null, /datum/io_backend/sql, "SELECT ckey, entry FROM [format_table_name("whitelist")] WHERE kind = 'job'", null, /proc/jobwhitelist_rows_arrived)
		return
	else
		GLOB.job_whitelist.Cut()
		var/text = file2text("[global.config.directory]/jobwhitelist.txt")
		if (!text)
			log_world("Failed to load [global.config.directory]/jobwhitelist.txt")
		else
			var/list/lines = splittext(text, "\n") // Now we've got a bunch of "ckey = something" strings in a list
			for(var/line in lines)
				line = trim(line)
				// Blank lines and `#` comments (the example file documents its format in them) are not entries.
				if(!length(line) || copytext(line, 1, 2) == "#")
					continue
				var/list/left_and_right /*: list(text) */ = splittext(line, " - ") // Split it on the dash into left and right
				if(LAZYLEN(left_and_right) != 2)
					WARNING("Job whitelist entry is invalid: [line]") // If we didn't end up with a left and right, the line is bad
					continue
				var/key = left_and_right[1]
				if(key != ckey(key))
					WARNING("Job whitelist entry appears to have key, not ckey: [line]") // The key contains invalid ckey characters
					continue
				var/list/our_whitelists /*: list(text) */ = GLOB.job_whitelist[key] // Try to see if we have one already and add to it
				if(!our_whitelists) // Guess this is their first/only whitelist entry
					our_whitelists = list()
					GLOB.job_whitelist[key] = our_whitelists
				our_whitelists += left_and_right[2]

/proc/reload_jobwhitelist() as null
	load_jobwhitelist()

/// io_job() callback: replaces the job whitelist with the database's rows.
/proc/jobwhitelist_rows_arrived(list/result, error as text) as null
	if(error)
		message_admins("Error loading jobwhitelist from database. Loading from [global.config.directory]/jobwhitelist.txt.")
		log_sql("Error loading jobwhitelist from database ([error]). Loading from [global.config.directory]/jobwhitelist.txt.")
		load_jobwhitelist(dbfail = TRUE)
		return
	GLOB.job_whitelist.Cut()
	for(var/list/row as anything in result["rows"])
		var/ckey = row[1]
		var/list/our_whitelists = GLOB.job_whitelist[ckey]
		if(!our_whitelists) // Guess this is their first/only whitelist entry
			our_whitelists = list()
			GLOB.job_whitelist[ckey] = our_whitelists
		our_whitelists += row[2]

/// Why M may not take job `rank`, or null (admission.md D7). A job that needs no whitelist, the visitor title and admins pass.
/proc/job_whitelist_refusal(mob/M, rank as text) /*returns: path*/
	var/datum/job/job = SSjob.get_job(rank)
	if(!job || !job.whitelist_only)
		return null
	// Visitor not Assistant
	if(rank == JOB_ALT_VISITOR)
		return null
	// Let R_ADMIN permission bypass the whitelist
	if(admin_can(M?.client, R_ADMIN))
		return null
	if(GLOB.job_whitelist && M && M.client && rank)
		var/list/our_whitelists /*: list(text) */ = GLOB.job_whitelist[M.client.ckey]
		if(("All" in our_whitelists) || (rank in our_whitelists))
			return null
	return /datum/msg/join/not_whitelisted_job

/proc/is_lang_whitelisted(mob/M, datum/language/language) as num
	//They are admin or the whitelist isn't in use
	if(whitelist_overrides(M))
		return TRUE

	//You did something wrong
	if(!M || !language)
		return FALSE

	//The language isn't even whitelisted
	if(!(language.flags & WHITELISTED))
		return TRUE

	//Search the whitelist
	var/list/our_whitelists /*: list(text) */ = GLOB.language_whitelist[M.ckey]
	if("All" in our_whitelists)
		return TRUE
	if(language.name in our_whitelists)
		return TRUE

	return FALSE

/proc/is_borg_whitelisted(mob/M, module as text) as num
	//They are admin or the whitelist isn't in use
	if(whitelist_overrides(M))
		return 1

	//You did something wrong
	if(!M || !module)
		return 0

	//Module is not even whitelisted
	if(!(module in GLOB.whitelisted_module_types))
		return 1

	//If we have a loaded file, search it
	var/list/our_whitelists /*: list(text) */ = GLOB.robot_whitelist[M.ckey]
	if("All" in our_whitelists)
		return TRUE
	if(module in our_whitelists)
		return TRUE

/proc/whitelist_overrides(client/C) as num
	if(!CONFIG_GET(flag/usealienwhitelist))
		return TRUE
	if(ismob(C)) //Someone fed a mob into this by mistake. Bad, but we planned ahead for these mistakes.
		var/mob/mob = C
		C = mob.client

	if(check_rights_for(C, R_ADMIN|R_EVENT|R_DEBUG))
		return TRUE

	return FALSE

#undef WHITELISTFILE
#undef VALID_KINDS
