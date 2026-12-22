// Based on Aurora's anti-spam system.
/client/
	var/last_message_time = 0 as num
	var/spam_alert = 0 as num

/client/proc/handle_spam_prevention(mute_type = MUTE_ALL as num, spam_delay = 0.5 SECONDS) as null
	if(ELAPSED(src, last_message_time, CLOCK_WORLD) < spam_delay)
		spam_alert++
		if(spam_alert > 5)
			cmd_admin_mute(src.mob, mute_type, TRUE)
	else
		spam_alert = max(0, spam_alert - 1)
	STAMP(src, last_message_time, CLOCK_WORLD)
