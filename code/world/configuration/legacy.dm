/datum/controller/configuration/proc/LoadModes() as null
	gamemode_cache = typecacheof(/datum/game_mode, TRUE)
	modes = list()
	mode_names = list()
	votable_modes = list()
	for(var/T /*: path /datum/game_mode */ in gamemode_cache)
		// I wish I didn't have to instance the game modes in order to look up
		// their information, but it is the only way (at least that I know of).
		var/datum/game_mode/M = new T()

		if(M.config_tag)
			if(!(M.config_tag in modes))		// ensure each mode is added only once
				LAZYADD(modes, M.config_tag)
				mode_names[M.config_tag] = M.name
				//mode_reports[M.config_tag] = M.generate_report()
				//mode_false_report_weight[M.config_tag] = M.false_report_weight
				if(M.votable)
					LAZYADD(votable_modes, M.config_tag)
		spent(M)
	LAZYADD(votable_modes, "extended")

/datum/controller/configuration/proc/pick_mode(mode_name as text) as /datum/game_mode
	// I wish I didn't have to instance the game modes in order to look up
	// their information, but it is the only way (at least that I know of).
	// ^ This guy didn't try hard enough
	for(var/T /*: path /datum/game_mode */ in gamemode_cache)
		var/datum/game_mode/M /*: path /datum/game_mode */ = T
		var/ct = initial(M.config_tag)
		if(ct && ct == mode_name)
			return new T
	return new /datum/game_mode/extended()
