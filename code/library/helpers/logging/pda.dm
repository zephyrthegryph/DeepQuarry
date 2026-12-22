/// Logging for PDA messages sent
/proc/log_pda(text as text, list/data) as null
	logger.Log(LOG_CATEGORY_PDA, text, data)
