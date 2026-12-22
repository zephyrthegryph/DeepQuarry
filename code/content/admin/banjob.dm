//This file was auto-corrected by findeclaration.exe on 25.5.2012 20:42:32

GLOBAL_VAR(jobban_runonce)			/* Updates legacy bans with new info */ //: num|null
GLOBAL_LIST_EMPTY(jobban_keylist) /* to store the keys & ranks */ //: list(text)

/proc/jobban_fullban(mob/M, rank, reason as text) as null
	if (!M || !M.key) return
	LAZYADD(GLOB.jobban_keylist, "[M.ckey] - [rank] ## [reason]")
	jobban_savebanfile()

//returns a reason if M is banned from rank, returns 0 otherwise
/proc/jobban_isbanned(mob/M, rank as text) as num|text
	READS_FROM() // the job bans are admin records, not round state
	if(M && rank)
		/*
		if(_jobban_isbanned(M, rank)) return "Reason Unspecified"	//for old jobban
		*/

		if (guest_jobbans(rank))
			if(CONFIG_GET(flag/guest_jobban) && IsGuestKey(M.key))
				return "Guest Job-ban"
			if(CONFIG_GET(flag/usewhitelist) && !check_whitelist(M))
				return "Whitelisted Job"

		return ckey_is_jobbanned(M.ckey, rank)
	return 0

/proc/ckey_is_jobbanned(check_key as text, rank as text) as num|text
	READS_FROM() // the job ban list is an admin record, not round state
	for(var/s in read_once(GLOB.jobban_keylist))
		if(findtext(s,"[check_key] - [rank]") == 1 )
			var/startpos = findtext(s, "## ")+3
			if(startpos && startpos<length(s))
				var/text = copytext(s, startpos, 0)
				if(text)
					return text
			return "Reason Unspecified"
	return 0

/proc/jobban_loadbanfile() as null
	if(CONFIG_GET(flag/ban_legacy_system))
		var/savefile/S=new("data/job_full.ban")
		S["keys[0]"] >> GLOB.jobban_keylist
		log_admin("Loading jobban_rank")
		S["runonce"] >> GLOB.jobban_runonce

		if (!length(GLOB.jobban_keylist))
			GLOB.jobban_keylist=list()
			log_admin("jobban_keylist was empty")
	else
		if(!SSdbcore.IsConnected())
			log_sql("Database connection failed. Reverting to the legacy ban system.")
			CONFIG_SET(flag/ban_legacy_system, TRUE)
			jobban_loadbanfile()
			return

		// Job permabans and tempbans (io_job: added to the keylist when the rows arrive).
		io_job(null, /datum/io_backend/sql, "SELECT ckey, job FROM erro_ban WHERE bantype = 'JOB_PERMABAN' AND isnull(unbanned)", null, /proc/jobban_rows_arrived)
		io_job(null, /datum/io_backend/sql, "SELECT ckey, job FROM erro_ban WHERE bantype = 'JOB_TEMPBAN' AND isnull(unbanned) AND expiration_time > Now()", null, /proc/jobban_rows_arrived)

/// io_job() callback: adds loaded job bans to the keylist.
/proc/jobban_rows_arrived(list/result, error as text) as null
	if(error)
		log_sql("Loading job bans failed: [error]")
		return
	for(var/list/row as anything in result["rows"])
		LAZYOR(GLOB.jobban_keylist, "[row[1]] - [row[2]]")

/proc/jobban_savebanfile() as null
	var/savefile/S=new("data/job_full.ban")
	S["keys[0]"] << GLOB.jobban_keylist

/proc/jobban_unban(mob/M, rank) as null
	jobban_remove("[M.ckey] - [rank]")
	jobban_savebanfile()

/proc/ban_unban_log_save(formatted_log as text) as null
	text2file(formatted_log,"data/ban_unban_log.txt")

/proc/jobban_remove(X as text) as num
	for (var/i = 1; i <= length(GLOB.jobban_keylist); i++)
		if( findtext(GLOB.jobban_keylist[i], "[X]") )
			GLOB.jobban_keylist.Remove(GLOB.jobban_keylist[i])
			jobban_savebanfile()
			return 1
	return 0

/hook/startup/proc/loadJobBans() as num
	jobban_loadbanfile()
	return 1
