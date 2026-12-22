/**
 * Logs a message to the mob_tags log, including the mobs tag
 * Arguments:
 * * text - text to log.
 */
/proc/log_mob_tag(mob/source, text as text, list/data) as null
	logger.Log(LOG_CATEGORY_DEBUG_MOBTAG, text, data)

/// Logs a message in a mob's individual log, and in the global logs as well if log_globally is true
/mob/log_message(message as text, message_type as num, color = null as text, log_globally = TRUE as num, list/data)
	if(!LAZYLEN(message))
		stack_trace("Empty message")
		return

	// Cannot use the list as a map if the key is a number, so we stringify it (thank you BYOND)
	var/smessage_type = GLOB.logtype_to_string[message_type]

	//This makes readability a bit better for admins.
	var/list/timestamped_message /*: list(text = null|num|text) */ = list(
		"time" = world.timeofday,
		"name" = name,
		"ckey" = ckey,
		"loc" = loc_name(src),
		"event_id" = LAZYLEN(LAZYACCESS(STATE_GET(src, mob_misc, logging), smessage_type)),
		"message" = message,
		"color" = color
	)

	if(!CONFIG_GET(flag/database_logging))
		var/list/own_log = STATE_GET(src, mob_misc, logging)
		if(!own_log)
			own_log = list()
			STATE_SET(src, mob_misc, logging, own_log)
		if(!islist(own_log[smessage_type]))
			own_log[smessage_type] = list()
		UNTYPED_LIST_ADD(own_log[smessage_type], timestamped_message)

	if(HAS_CONNECTED_PLAYER(src))
		if(CONFIG_GET(flag/database_logging))
			db_log_insert(src, message, smessage_type, color)
		else
			if(!islist(LAZYACCESS(persistent_client.logging, smessage_type)))
				LAZYSET(persistent_client.logging, smessage_type, list())
			UNTYPED_LIST_ADD(persistent_client.logging[smessage_type], timestamped_message)

	..()
